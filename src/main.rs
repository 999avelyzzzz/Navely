mod app;
mod audio;
mod config;
mod covers;
mod demo;
mod fonts;
mod lyrics_web;
mod model;
mod subsonic;
mod theme;
mod views;
mod widgets;

use app::App;

fn main() -> eframe::Result<()> {
    if let Some(index) = std::env::args().position(|arg| arg == "--lyrics") {
        let cfg = config::load();
        let Some(client) = app::App::client_from(&cfg) else {
            println!("no server configured");
            return Ok(());
        };
        let id = std::env::args().nth(index + 1).unwrap_or_default();
        let artist = std::env::args().nth(index + 2).unwrap_or_default();
        let title = std::env::args().nth(index + 3).unwrap_or_default();
        if artist.is_empty() {
            match client.lyrics(&id, "", "") {
                Ok(lyrics) => {
                    println!("navidrome: synced={} lines={}", lyrics.synced, lyrics.lines.len());
                    for line in lyrics.lines.iter().take(20) {
                        println!("{:>7}  {}", line.start, line.text);
                    }
                }
                Err(err) => println!("error: {err}"),
            }
            return Ok(());
        }
        match lyrics_web::resolve(Some(&client), &id, &artist, &title, 0) {
            Some((source, lyrics)) => {
                println!(
                    "{}: synced={} lines={}",
                    source.name(),
                    lyrics.synced,
                    lyrics.lines.len()
                );
                for line in lyrics.lines.iter().take(20) {
                    println!("{:>7}  {}", line.start, line.text);
                }
            }
            None => println!("no lyrics for {artist} — {title}"),
        }
        return Ok(());
    }

    if let Some(index) = std::env::args().position(|arg| arg == "--lyrics-web") {
        let mut args = std::env::args().skip(index + 1);
        let artist = args.next().unwrap_or_default();
        let title = args.next().unwrap_or_default();
        let mut found = false;
        if let Some(lyrics) = lyrics_web::genius(&artist, &title) {
            println!("genius: synced={} lines={}", lyrics.synced, lyrics.lines.len());
            for line in lyrics.lines.iter().take(8) {
                println!("{:>7}  {}", line.start, line.text);
            }
            found = true;
        }
        if let Some(lyrics) = lyrics_web::lrclib(&artist, &title, 0) {
            println!("lrclib: synced={} lines={}", lyrics.synced, lyrics.lines.len());
            for line in lyrics.lines.iter().take(8) {
                println!("{:>7}  {}", line.start, line.text);
            }
            found = true;
        }
        if !found {
            println!("no online lyrics for {artist} — {title}");
        }
        return Ok(());
    }

    if std::env::args().any(|arg| arg == "--dump") {
        let cfg = config::load();
        let Some(client) = app::App::client_from(&cfg) else {
            println!("no server configured");
            return Ok(());
        };
        match client.albums("alphabeticalByName", 8, 0) {
            Ok(list) => {
                for album in list {
                    println!("{} | {} | {}", album.name, album.artist, album.cover_id);
                }
            }
            Err(err) => println!("error: {err}"),
        }
        return Ok(());
    }

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 820.0])
            .with_min_inner_size([940.0, 620.0])
            .with_app_id("navely")
            .with_title("Navely"),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };

    eframe::run_native(
        "Navely",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}
