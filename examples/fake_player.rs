//! Plays silence with track details, to try the widget without a real player:
//! `cargo run --example fake_player`, then `cargo run -- --any`. Stops by itself after 40 s.
use windows::Foundation::Uri;
use windows::Media::Core::MediaSource;
use windows::Media::MediaPlaybackType;
use windows::Media::Playback::{MediaPlaybackItem, MediaPlayer};
use windows::core::{HSTRING, Result};

fn main() -> Result<()> {
    let file = std::env::temp_dir().join("ytmusic-bar-silence.wav");
    let size: u32 = 8000 * 60;
    let mut wav = Vec::new();
    wav.extend(b"RIFF");
    wav.extend((size + 36).to_le_bytes());
    wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    wav.extend(8000u32.to_le_bytes());
    wav.extend(8000u32.to_le_bytes());
    wav.extend(b"\x01\0\x08\0data");
    wav.extend(size.to_le_bytes());
    wav.resize(wav.len() + size as usize, 128);
    std::fs::write(&file, wav).expect("write the test sound");

    let uri = Uri::CreateUri(&HSTRING::from(format!("file:///{}", file.display()).replace('\\', "/")))?;
    let item = MediaPlaybackItem::Create(&MediaSource::CreateFromUri(&uri)?)?;
    let details = item.GetDisplayProperties()?;
    details.SetType(MediaPlaybackType::Music)?;
    let music = details.MusicProperties()?;
    music.SetTitle(&HSTRING::from("Canção de teste com um título bem comprido"))?;
    music.SetArtist(&HSTRING::from("Artista de Teste"))?;
    music.SetAlbumTitle(&HSTRING::from("Álbum"))?;
    item.ApplyDisplayProperties(&details)?;
    let player = MediaPlayer::new()?;
    player.SetSource(&item)?;
    player.Play()?;
    std::thread::sleep(std::time::Duration::from_secs(40));
    Ok(())
}
