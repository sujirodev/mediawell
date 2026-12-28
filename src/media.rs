//! Reads and controls what is playing through the Windows media session API.
use windows::Graphics::Imaging::*;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::core::Result;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Track {
    pub source: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub playing: bool,
}

#[derive(Clone, Copy, Debug)]
pub enum Command {
    Previous,
    Toggle,
    Next,
}

pub struct Media {
    manager: Manager,
}

impl Media {
    pub fn connect() -> Result<Self> {
        Ok(Self { manager: Manager::RequestAsync()?.join()? })
    }

    pub fn tracks(&self) -> Result<Vec<(Session, Track)>> {
        let sessions = self.manager.GetSessions()?;
        let mut found = Vec::new();
        for i in 0..sessions.Size()? {
            let session = sessions.GetAt(i)?;
            // a player may close while it is being read
            if let Ok(track) = describe(&session) {
                found.push((session, track));
            }
        }
        Ok(found)
    }
}

fn describe(session: &Session) -> Result<Track> {
    let info = session.TryGetMediaPropertiesAsync()?.join()?;
    Ok(Track {
        source: session.SourceAppUserModelId()?.to_string_lossy(),
        title: info.Title()?.to_string_lossy(),
        artist: info.Artist()?.to_string_lossy(),
        album: info.AlbumTitle()?.to_string_lossy(),
        playing: session.GetPlaybackInfo()?.PlaybackStatus()? == Status::Playing,
    })
}

/// Side of the cover, in pixels.
pub const COVER: u32 = 128;

/// The album cover as COVER x COVER pixels, 4 bytes each (blue, green, red, unused), top row first.
pub fn cover(session: &Session) -> Result<Vec<u8>> {
    let stream = session.TryGetMediaPropertiesAsync()?.join()?.Thumbnail()?.OpenReadAsync()?.join()?;
    let decoder = BitmapDecoder::CreateAsync(&stream)?.join()?;
    let (width, height, x, y) = fill(decoder.PixelWidth()?, decoder.PixelHeight()?);
    let transform = BitmapTransform::new()?;
    transform.SetScaledWidth(width)?;
    transform.SetScaledHeight(height)?;
    transform.SetInterpolationMode(BitmapInterpolationMode::Fant)?;
    transform.SetBounds(BitmapBounds { X: x, Y: y, Width: COVER, Height: COVER })?;
    let pixels = decoder
        .GetPixelDataTransformedAsync(
            BitmapPixelFormat::Bgra8,
            BitmapAlphaMode::Ignore,
            &transform,
            ExifOrientationMode::IgnoreExifOrientation,
            ColorManagementMode::DoNotColorManage,
        )?
        .join()?;
    Ok(pixels.DetachPixelData()?.to_vec())
}

/// Scaled width and height that cover the square, and where the centred square starts.
fn fill(width: u32, height: u32) -> (u32, u32, u32, u32) {
    let short = width.min(height);
    let (width, height) = (width * COVER / short, height * COVER / short);
    (width, height, (width - COVER) / 2, (height - COVER) / 2)
}

pub fn run(session: &Session, command: Command) -> Result<bool> {
    match command {
        Command::Previous => session.TrySkipPreviousAsync()?.join(),
        Command::Toggle => session.TryTogglePlayPauseAsync()?.join(),
        Command::Next => session.TrySkipNextAsync()?.join(),
    }
}

/// Browsers report themselves, not the site. YouTube Music fills in the album, ordinary YouTube videos do not.
pub fn is_youtube_music(track: &Track) -> bool {
    let source = track.source.to_lowercase();
    let own_app = ["youtube-music", "youtube music", "ytmusic"].iter().any(|name| source.contains(name));
    let browser = ["chrome", "msedge", "brave", "vivaldi", "opera", "firefox", "308046b0af4a39cb"]
        .iter()
        .any(|name| source.contains(name));
    own_app || (browser && !track.album.is_empty())
}

/// The playing track wins over a paused one.
pub fn pick(tracks: Vec<(Session, Track)>, any: bool) -> Option<(Session, Track)> {
    let mut wanted: Vec<_> = tracks
        .into_iter()
        .filter(|(_, t)| !t.title.is_empty() && (any || is_youtube_music(t)))
        .collect();
    wanted.sort_by_key(|(_, t)| !t.playing);
    wanted.into_iter().next()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(source: &str, album: &str) -> Track {
        Track { source: source.into(), album: album.into(), title: "Song".into(), ..Default::default() }
    }

    #[test]
    fn cover_is_cropped_to_the_centre() {
        assert_eq!(fill(544, 544), (128, 128, 0, 0));
        assert_eq!(fill(1280, 720), (227, 128, 49, 0));
        assert_eq!(fill(100, 200), (128, 256, 0, 64));
    }

    #[test]
    fn browser_needs_an_album() {
        assert!(is_youtube_music(&track("Chrome", "Album")));
        assert!(!is_youtube_music(&track("Chrome", "")));
    }

    #[test]
    fn desktop_app_does_not_need_an_album() {
        assert!(is_youtube_music(&track("com.github.th-ch.youtube-music", "")));
    }

    #[test]
    fn other_players_are_ignored() {
        assert!(!is_youtube_music(&track("Spotify.exe", "Album")));
    }
}
