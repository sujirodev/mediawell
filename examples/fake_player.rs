//! Plays silence with track details, to try the widget without a real player:
//! `cargo run --example fake_player`, then `cargo run -- --player fake_player`. Stops by itself after 40 s.
use windows::Foundation::Uri;
use windows::Media::Core::MediaSource;
use windows::Media::MediaPlaybackType;
use windows::Media::Playback::{MediaPlaybackItem, MediaPlayer};
use windows::Storage::StorageFile;
use windows::Storage::Streams::RandomAccessStreamReference;
use windows::core::{HSTRING, Result};

fn main() -> Result<()> {
    let file = std::env::temp_dir().join("mediawell-silence.wav");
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
    music.SetTitle(&HSTRING::from("Midnight Drive"))?;
    music.SetArtist(&HSTRING::from("The Example Band"))?;
    music.SetAlbumTitle(&HSTRING::from("Example Album"))?;
    details.SetThumbnail(&cover()?)?;
    item.ApplyDisplayProperties(&details)?;
    let player = MediaPlayer::new()?;
    player.SetSource(&item)?;
    player.Play()?;
    std::thread::sleep(std::time::Duration::from_secs(40));
    Ok(())
}

/// A made-up album cover: a sun over dark hills, as a bitmap file.
fn cover() -> Result<RandomAccessStreamReference> {
    const SIDE: i32 = 256;
    let mut bitmap = b"BM".to_vec();
    bitmap.extend((54 + SIDE * SIDE * 4).to_le_bytes());
    bitmap.extend([0, 0, 0, 0, 54, 0, 0, 0, 40, 0, 0, 0]);
    bitmap.extend(SIDE.to_le_bytes());
    bitmap.extend((-SIDE).to_le_bytes());
    bitmap.extend([1, 0, 32, 0]);
    bitmap.extend([0; 24]);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let hill = 185.0 + 18.0 * (x as f32 / 28.0).sin();
            let sun = (x - 128).pow(2) + (y - 120).pow(2) < 62 * 62;
            let [r, g, b] = if y as f32 > hill {
                [38, 18, 66]
            } else if sun {
                [255, 214 - (y / 2) as u8, 96]
            } else {
                [70 + (y / 2) as u8, 40 + (y / 4) as u8, 140]
            };
            bitmap.extend([b, g, r, 255]);
        }
    }
    let path = std::env::temp_dir().join("mediawell-cover.bmp");
    std::fs::write(&path, bitmap).expect("write the test cover");
    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path.as_os_str()))?.join()?;
    RandomAccessStreamReference::CreateFromFile(&file)
}
