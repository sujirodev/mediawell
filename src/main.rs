#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod media;
mod theme;
mod widget;

fn main() -> windows::core::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |name: &str| args.iter().any(|a| a == name);
    if has("--status") {
        for (_, track) in media::Media::connect()?.tracks()? {
            println!("youtube_music={} {track:#?}", media::is_youtube_music(&track));
        }
        return Ok(());
    }
    if has("--close") {
        widget::close();
        return Ok(());
    }
    widget::run(has("--any"))
}
