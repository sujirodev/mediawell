#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod bars;
mod draw;
mod media;
mod menu;
mod player;
mod settings;
mod startup;
mod theme;
mod widget;

fn main() -> windows::core::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let has = |name: &str| args.iter().any(|a| a == name);
    if has("--status") {
        for (_, track) in media::Media::connect()?.tracks()? {
            println!("{:?} {track:#?}", media::kind(&track));
        }
        return Ok(());
    }
    if has("--close") {
        widget::close();
        return Ok(());
    }
    let after = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1));
    if let Some(word) = after("--do") {
        std::process::exit(!widget::remote(word) as i32);
    }
    let player = after("--player").cloned();
    widget::run(player.or(has("--any").then(String::new)), !has("--quiet"))
}
