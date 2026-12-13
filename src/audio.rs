//! Playback through mpv.
//!
//! mpv runs as one long-lived process with an idle loop. The UI sends it
//! commands over its control socket and reads the answers, so a track change
//! does not restart the player and the stream starts without a full download.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

#[derive(Clone, Copy)]
enum Prop {
    TimePos,
    Duration,
}

pub struct Audio {
    child: Option<Child>,
    socket: PathBuf,
    writer: Option<UnixStream>,
    rx: Option<Receiver<Value>>,
    pending: HashMap<u64, Prop>,
    next_id: u64,
    time_pos: f64,
    duration: f64,
    ended: bool,
    volume: f32,
    last_ask: Option<Instant>,
    pub error: Option<String>,
}

impl Audio {
    pub fn new() -> Audio {
        Audio {
            child: None,
            socket: std::env::temp_dir().join(format!("navely-mpv-{}.sock", std::process::id())),
            writer: None,
            rx: None,
            pending: HashMap::new(),
            next_id: 1,
            time_pos: 0.0,
            duration: 0.0,
            ended: false,
            volume: 0.8,
            last_ask: None,
            error: None,
        }
    }

    /// Is mpv installed? The answer is checked once.
    pub fn available() -> bool {
        static FOUND: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *FOUND.get_or_init(|| {
            Command::new("mpv")
                .arg("--version")
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .map(|status| status.success())
                .unwrap_or(false)
        })
    }

    pub fn status(&self) -> String {
        match (&self.error, self.writer.is_some()) {
            (Some(err), _) => err.clone(),
            (None, true) => "mpv playback ready".to_string(),
            (None, false) => {
                if Audio::available() {
                    "mpv found · starts on the first play".to_string()
                } else {
                    "mpv not found · install mpv to play audio".to_string()
                }
            }
        }
    }

    fn connect(&mut self) -> Result<(), String> {
        if self.writer.is_some() {
            return Ok(());
        }
        let _ = std::fs::remove_file(&self.socket);
        let mut command = Command::new("mpv");
        command
            .arg("--no-video")
            .arg("--no-terminal")
            .arg("--idle=yes")
            .arg("--force-window=no")
            .arg("--keep-open=no")
            .arg("--really-quiet")
            .arg(format!("--input-ipc-server={}", self.socket.display()))
            .arg(format!("--volume={:.0}", self.volume * 100.0))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if let Ok(driver) = std::env::var("NAVELY_MPV_AO") {
            if !driver.trim().is_empty() {
                command.arg(format!("--ao={}", driver.trim()));
            }
        }
        if let Ok(extra) = std::env::var("NAVELY_MPV_ARGS") {
            for arg in extra.split_whitespace() {
                command.arg(arg);
            }
        }
        let child = command
            .spawn()
            .map_err(|e| format!("mpv could not start: {e}"))?;
        self.child = Some(child);

        let mut connected = None;
        for _ in 0..150 {
            if self.socket.exists() {
                if let Ok(stream) = UnixStream::connect(&self.socket) {
                    connected = Some(stream);
                    break;
                }
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let stream = connected.ok_or_else(|| "mpv control socket did not open".to_string())?;
        let reader = stream
            .try_clone()
            .map_err(|e| format!("mpv stream failed: {e}"))?;
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            for line in BufReader::new(reader).lines().map_while(Result::ok) {
                if let Ok(value) = serde_json::from_str::<Value>(&line) {
                    if tx.send(value).is_err() {
                        break;
                    }
                }
            }
        });
        self.writer = Some(stream);
        self.rx = Some(rx);
        self.error = None;
        Ok(())
    }

    fn send(&mut self, value: Value) {
        if let Some(writer) = self.writer.as_mut() {
            let line = format!("{value}\n");
            let _ = writer.write_all(line.as_bytes());
        }
    }

    fn ask(&mut self, name: &str, prop: Prop) {
        let id = self.next_id;
        self.next_id += 1;
        self.pending.insert(id, prop);
        self.send(json!({"command": ["get_property", name], "request_id": id}));
    }

    /// Start one stream. `url` carries the server credentials.
    pub fn play_url(&mut self, url: &str) -> Result<(), String> {
        if let Err(err) = self.connect() {
            self.error = Some(err.clone());
            return Err(err);
        }
        self.pending.clear();
        self.ended = false;
        self.time_pos = 0.0;
        self.duration = 0.0;
        self.send(json!({"command": ["set", "pause", "no"]}));
        self.send(json!({"command": ["loadfile", url, "replace"]}));
        self.last_ask = None;
        Ok(())
    }

    /// Stop the current stream and forget its position.
    pub fn stop(&mut self) {
        self.ended = false;
        self.time_pos = 0.0;
        self.duration = 0.0;
        self.send(json!({"command": ["stop"]}));
    }

    pub fn pause(&mut self) {
        self.send(json!({"command": ["set", "pause", "yes"]}));
    }

    pub fn resume(&mut self) {
        self.send(json!({"command": ["set", "pause", "no"]}));
    }

    pub fn seek(&mut self, secs: f32) {
        let target = secs.max(0.0) as f64;
        self.time_pos = target;
        self.send(json!({"command": ["seek", target, "absolute"]}));
    }

    pub fn set_volume(&mut self, volume: f32) {
        self.volume = volume.clamp(0.0, 1.5);
        let percent = (self.volume * 100.0).round();
        self.send(json!({"command": ["set", "volume", format!("{percent:.0}")]}));
    }

    pub fn volume(&self) -> f32 {
        self.volume
    }

    /// Read the answers of mpv. Call once per frame.
    pub fn poll(&mut self) {
        let Some(rx) = self.rx.as_ref() else {
            return;
        };
        loop {
            let Ok(value) = rx.try_recv() else {
                break;
            };
            if let Some(id) = value.get("request_id").and_then(|v| v.as_u64()) {
                if let Some(prop) = self.pending.remove(&id) {
                    let data = value.get("data");
                    match prop {
                        Prop::TimePos => {
                            if let Some(pos) = data.and_then(|v| v.as_f64()) {
                                self.time_pos = pos;
                            }
                        }
                        Prop::Duration => {
                            if let Some(dur) = data.and_then(|v| v.as_f64()) {
                                self.duration = dur;
                            }
                        }
                    }
                }
                continue;
            }
            match value.get("event").and_then(|v| v.as_str()) {
                Some("end-file") => {
                    // mpv also reports the end of the old file when it loads a
                    // new one. Only a real end of stream moves the queue on.
                    let reason = value.get("reason").and_then(|v| v.as_str()).unwrap_or("");
                    if reason == "eof" || reason == "error" {
                        self.ended = true;
                    }
                }
                Some("file-loaded") => self.time_pos = 0.0,
                _ => {}
            }
        }
    }

    /// Ask mpv for the position and the length, at most four times a second.
    pub fn tick(&mut self) {
        if self.writer.is_none() {
            return;
        }
        if let Some(at) = self.last_ask {
            if at.elapsed() < Duration::from_millis(250) {
                return;
            }
        }
        self.last_ask = Some(Instant::now());
        self.ask("time-pos", Prop::TimePos);
        self.ask("duration", Prop::Duration);
    }

    pub fn position(&self) -> Option<f32> {
        if self.writer.is_none() {
            None
        } else {
            Some(self.time_pos as f32)
        }
    }

    pub fn duration(&self) -> Option<f32> {
        if self.duration > 0.0 {
            Some(self.duration as f32)
        } else {
            None
        }
    }

    /// True after the current file finished playing.
    pub fn ended(&self) -> bool {
        self.ended
    }
}

impl Drop for Audio {
    fn drop(&mut self) {
        self.send(json!({"command": ["quit"]}));
        let _ = std::fs::remove_file(&self.socket);
        if let Some(child) = self.child.as_mut() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}
