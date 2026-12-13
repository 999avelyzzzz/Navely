use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use egui::{ColorImage, Context, TextureHandle, TextureOptions};

use crate::subsonic::Client;

const MAX_TEXTURES: usize = 160;
const TEXTURE_BUDGET: u64 = 64 * 1024 * 1024;
const WORKERS: usize = 6;
const PREFETCH_QUEUE: usize = 48;
const RETRY_AFTER: Duration = Duration::from_secs(20);
const FETCH_TIMEOUT: u64 = 15;

struct Job {
    key: String,
    url: String,
    px: u32,
}

enum Loaded {
    Image(String, ColorImage),
    Failed(String),
    Written(PathBuf, u64, u64),
}

#[derive(Default)]
struct Queue {
    urgent: VecDeque<Job>,
    ahead: VecDeque<Job>,
}

pub fn cache_dir() -> PathBuf {
    dirs::cache_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("navely")
        .join("covers")
}

fn file_for(key: &str) -> PathBuf {
    cache_dir().join(format!("{:x}.img", md5::compute(key.as_bytes())))
}

fn debug_on() -> bool {
    std::env::var("NAVELY_COVER_DEBUG").is_ok()
}

fn trace(message: String) {
    if debug_on() {
        eprintln!("[covers] {message}");
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn prepare(bytes: &[u8], px: u32) -> Option<(image::DynamicImage, ColorImage)> {
    let image = image::load_from_memory(bytes).ok()?;
    let image = if image.width().max(image.height()) > px {
        image.resize(px, px, image::imageops::FilterType::Triangle)
    } else {
        image
    };
    let rgba = image.to_rgba8();
    let color = ColorImage::from_rgba_unmultiplied(
        [rgba.width() as usize, rgba.height() as usize],
        rgba.as_raw(),
    );
    Some((image, color))
}

fn write_cached(path: &PathBuf, image: &image::DynamicImage) -> Option<u64> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).ok()?;
    }
    let mut out = Vec::new();
    let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 78);
    encoder.encode_image(&image.to_rgb8()).ok()?;
    std::fs::write(path, &out).ok()?;
    Some(out.len() as u64)
}

fn worker(queue: Arc<(Mutex<Queue>, Condvar)>, done: Sender<Loaded>) {
    loop {
        let job = {
            let (lock, cvar) = &*queue;
            let mut guard = match lock.lock() {
                Ok(guard) => guard,
                Err(_) => return,
            };
            loop {
                if let Some(job) = guard.urgent.pop_front() {
                    break job;
                }
                if let Some(job) = guard.ahead.pop_front() {
                    break job;
                }
                guard = match cvar.wait(guard) {
                    Ok(guard) => guard,
                    Err(_) => return,
                };
            }
        };

        let started = Instant::now();
        let path = file_for(&job.key);
        let mut color = std::fs::read(&path)
            .ok()
            .and_then(|bytes| prepare(&bytes, job.px))
            .map(|(_, color)| color);

        if color.is_none() {
            match crate::subsonic::fetch_timeout(&job.url, FETCH_TIMEOUT) {
                Ok(bytes) => {
                    if let Some((image, ready)) = prepare(&bytes, job.px) {
                        if let Some(size) = write_cached(&path, &image) {
                            let _ = done.send(Loaded::Written(path.clone(), size, now()));
                        }
                        color = Some(ready);
                    }
                }
                Err(err) => trace(format!("fetch failed {}: {err}", job.key)),
            }
        }

        trace(format!("done {} in {}ms", job.key, started.elapsed().as_millis()));
        match color {
            Some(color) => {
                let _ = done.send(Loaded::Image(job.key, color));
            }
            None => {
                let _ = done.send(Loaded::Failed(job.key));
            }
        }
    }
}

struct DiskFile {
    path: PathBuf,
    size: u64,
    time: u64,
}

pub struct CoverCache {
    /// Server the cached art belongs to, so two servers never share pictures.
    namespace: String,
    textures: HashMap<String, TextureHandle>,
    /// Textures removed last frame. They are dropped one frame later, so the
    /// GPU never destroys a texture that a submitted frame still uses.
    pending_free: Vec<TextureHandle>,
    last_used: HashMap<String, u64>,
    use_clock: u64,
    texture_bytes: u64,
    inflight: std::collections::HashSet<String>,
    failed: HashMap<String, Instant>,
    queue: Arc<(Mutex<Queue>, Condvar)>,
    done: Receiver<Loaded>,
    disk: Vec<DiskFile>,
    disk_total: u64,
    disk_limit: u64,
}

impl CoverCache {
    pub fn new(limit_mb: u32) -> CoverCache {
        let (done_tx, done_rx) = channel();
        let queue = Arc::new((Mutex::new(Queue::default()), Condvar::new()));
        for _ in 0..WORKERS {
            let shared = queue.clone();
            let tx = done_tx.clone();
            std::thread::spawn(move || worker(shared, tx));
        }

        let mut cache = CoverCache {
            namespace: String::new(),
            textures: HashMap::new(),
            pending_free: Vec::new(),
            last_used: HashMap::new(),
            use_clock: 0,
            texture_bytes: 0,
            inflight: std::collections::HashSet::new(),
            failed: HashMap::new(),
            queue,
            done: done_rx,
            disk: Vec::new(),
            disk_total: 0,
            disk_limit: limit_mb as u64 * 1024 * 1024,
        };
        cache.scan();
        cache.trim_disk();
        cache
    }

    fn scan(&mut self) {
        self.disk.clear();
        self.disk_total = 0;
        let Ok(entries) = std::fs::read_dir(cache_dir()) else {
            return;
        };
        for entry in entries.flatten() {
            let Ok(meta) = entry.metadata() else { continue };
            if !meta.is_file() {
                continue;
            }
            let time = meta
                .modified()
                .ok()
                .and_then(|m| m.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            self.disk_total += meta.len();
            self.disk.push(DiskFile {
                path: entry.path(),
                size: meta.len(),
                time,
            });
        }
    }

    /// Point the cache at one server. Art of the old server is dropped.
    pub fn set_namespace(&mut self, namespace: &str) {
        if self.namespace == namespace {
            return;
        }
        self.namespace = namespace.to_string();
        self.pending_free
            .extend(self.textures.drain().map(|(_, texture)| texture));
        self.last_used.clear();
        self.texture_bytes = 0;
        self.inflight.clear();
        self.failed.clear();
    }

    fn key_of(&self, id: &str, px: u32) -> String {
        format!("{}:{px}:{id}", self.namespace)
    }

    pub fn set_limit(&mut self, limit_mb: u32) {
        self.disk_limit = limit_mb as u64 * 1024 * 1024;
        self.trim_disk();
    }

    pub fn usage_mb(&self) -> (f64, f64) {
        (
            self.disk_total as f64 / (1024.0 * 1024.0),
            self.disk_limit as f64 / (1024.0 * 1024.0),
        )
    }

    pub fn clear(&mut self) {
        self.pending_free.extend(self.textures.drain().map(|(_, texture)| texture));
        self.last_used.clear();
        self.texture_bytes = 0;
        self.inflight.clear();
        self.failed.clear();
        if let Ok(entries) = std::fs::read_dir(cache_dir()) {
            for entry in entries.flatten() {
                let _ = std::fs::remove_file(entry.path());
            }
        }
        self.disk.clear();
        self.disk_total = 0;
    }

    fn push(&self, job: Job, urgent: bool) -> bool {
        let (lock, cvar) = &*self.queue;
        let Ok(mut guard) = lock.lock() else {
            return false;
        };
        if urgent {
            guard.urgent.push_back(job);
        } else {
            if guard.ahead.len() >= PREFETCH_QUEUE {
                trace(format!("dropped prefetch {}", job.key));
                return false;
            }
            guard.ahead.push_back(job);
        }
        cvar.notify_one();
        true
    }

    fn request(&mut self, client: Option<&Client>, id: &str, px: u32, urgent: bool) {
        if id.is_empty() {
            return;
        }
        let key = self.key_of(id, px);
        if self.textures.contains_key(&key) {
            return;
        }
        if self.inflight.contains(&key) {
            trace(format!("already in flight {key}"));
            return;
        }
        if let Some(at) = self.failed.get(&key) {
            if at.elapsed() < RETRY_AFTER {
                return;
            }
            self.failed.remove(&key);
        }
        let Some(client) = client else { return };
        let url = client.cover_url(id, px);
        // Only mark the job as in flight when it really entered the queue,
        // otherwise a dropped prefetch blocks this cover for the whole session.
        if self.push(Job { key: key.clone(), url, px }, urgent) {
            self.inflight.insert(key);
        }
    }

    /// Texture for one cover. The request is queued on the first call.
    pub fn get(&mut self, client: Option<&Client>, id: &str, px: u32) -> Option<TextureHandle> {
        if id.is_empty() {
            return None;
        }
        let key = self.key_of(id, px);
        if let Some(texture) = self.textures.get(&key) {
            let texture = texture.clone();
            self.use_clock += 1;
            self.last_used.insert(key, self.use_clock);
            return Some(texture);
        }
        self.request(client, id, px, true);
        None
    }

    pub fn prefetch(&mut self, client: Option<&Client>, ids: &[String], px: u32) {
        for id in ids {
            self.request(client, id, px, false);
        }
    }

    pub fn poll(&mut self, ctx: &Context) {
        let _drop_now = std::mem::take(&mut self.pending_free);
        while let Ok(message) = self.done.try_recv() {
            match message {
                Loaded::Image(key, image) => {
                    trace(format!("loaded {key}"));
                    self.inflight.remove(&key);
                    self.failed.remove(&key);
                    let texture = ctx.load_texture(key.clone(), image, TextureOptions::LINEAR);
                    let size = texture.size_vec2();
                    self.texture_bytes += (size.x * size.y * 4.0) as u64;
                    self.textures.insert(key.clone(), texture);
                    self.use_clock += 1;
                    self.last_used.insert(key, self.use_clock);
                    self.trim_textures();
                }
                Loaded::Failed(key) => {
                    trace(format!("failed {key}"));
                    self.inflight.remove(&key);
                    self.failed.insert(key, Instant::now());
                }
                Loaded::Written(path, size, time) => {
                    self.disk_total += size;
                    self.disk.push(DiskFile { path, size, time });
                    if self.disk_total > self.disk_limit {
                        self.trim_disk();
                    }
                }
            }
        }
    }

    fn trim_textures(&mut self) {
        while self.textures.len() > MAX_TEXTURES || self.texture_bytes > TEXTURE_BUDGET {
            let oldest = self
                .textures
                .keys()
                .min_by_key(|key| self.last_used.get(*key).copied().unwrap_or(0))
                .cloned();
            let Some(key) = oldest else { break };
            if let Some(texture) = self.textures.remove(&key) {
                let size = texture.size_vec2();
                self.texture_bytes = self
                    .texture_bytes
                    .saturating_sub((size.x * size.y * 4.0) as u64);
                self.pending_free.push(texture);
            }
            self.last_used.remove(&key);
        }
    }

    fn trim_disk(&mut self) {
        let target = self.disk_limit;
        while self.disk_total > target {
            let Some((index, _)) = self.disk.iter().enumerate().min_by_key(|(_, file)| file.time) else {
                break;
            };
            let file = self.disk.swap_remove(index);
            let _ = std::fs::remove_file(&file.path);
            self.disk_total = self.disk_total.saturating_sub(file.size);
        }
    }
}
