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
    /// Where the song starts, ends and was at the moment `at`, in units of 100 ns; `end` is 0 when the player does not say.
    pub start: i64,
    pub end: i64,
    pub position: i64,
    pub at: i64,
    pub can_seek: bool,
}

impl Track {
    /// How much has played by `now`, 0 to 1.
    pub fn progress(&self, now: i64) -> Option<f64> {
        let length = self.end - self.start;
        let since = if self.playing && self.at > 0 { now - self.at } else { 0 };
        (length > 0).then(|| ((self.position - self.start + since) as f64 / length as f64).clamp(0.0, 1.0))
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Command {
    Previous,
    Toggle,
    Next,
    /// To a part of the song, 0 to 1.
    Seek(f64),
    Volume(f32),
    /// Silences the player, or lets it sound again.
    Mute,
    /// Shows the player's window.
    Open,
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
    let playback = session.GetPlaybackInfo()?;
    let timeline = session.GetTimelineProperties()?;
    Ok(Track {
        source: session.SourceAppUserModelId()?.to_string_lossy(),
        title: info.Title()?.to_string_lossy(),
        artist: info.Artist()?.to_string_lossy(),
        album: info.AlbumTitle()?.to_string_lossy(),
        playing: playback.PlaybackStatus()? == Status::Playing,
        start: timeline.StartTime()?.ticks(),
        end: timeline.EndTime()?.ticks(),
        position: timeline.Position()?.ticks(),
        at: timeline.LastUpdatedTime()?.ticks(),
        can_seek: playback.Controls()?.IsPlaybackPositionEnabled()?,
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

pub fn run(session: &Session, track: &Track, command: Command) -> Result<bool> {
    match command {
        Command::Previous => session.TrySkipPreviousAsync()?.join(),
        Command::Toggle => session.TryTogglePlayPauseAsync()?.join(),
        Command::Next => session.TrySkipNextAsync()?.join(),
        Command::Seek(part) => {
            let to = track.start + ((track.end - track.start) as f64 * part) as i64;
            session.TryChangePlaybackPositionAsync(to)?.join()
        }
        Command::Open => {
            crate::player::open(track);
            Ok(true)
        }
        Command::Volume(_) | Command::Mute => Ok(false), // not the session's: see player
    }
}

/// Where the sound comes from, as far as Windows tells.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    YouTubeMusic,
    /// YouTube and every other site.
    Browser,
    Spotify,
    Other,
}

/// Browsers report themselves, not the site. YouTube Music fills in the album, ordinary YouTube videos do not.
pub fn kind(track: &Track) -> Kind {
    let source = track.source.to_lowercase();
    let has = |names: &[&str]| names.iter().any(|name| source.contains(name));
    if has(&["youtube-music", "youtube music", "ytmusic"]) {
        Kind::YouTubeMusic
    } else if has(&["spotify"]) {
        Kind::Spotify
    } else if has(&["chrome", "msedge", "brave", "vivaldi", "opera", "firefox", "308046b0af4a39cb"]) {
        if track.album.is_empty() { Kind::Browser } else { Kind::YouTubeMusic }
    } else {
        Kind::Other
    }
}

/// The playing track wins over a paused one.
pub fn pick(tracks: Vec<(Session, Track)>, wanted: impl Fn(&Track) -> bool) -> Option<(Session, Track)> {
    let mut found: Vec<_> = tracks.into_iter().filter(|(_, t)| !t.title.is_empty() && wanted(t)).collect();
    found.sort_by_key(|(_, t)| !t.playing);
    found.into_iter().next()
}

/// Between two songs a player may report nothing for a moment. Whether that may be the case: the player of `shown` is
/// missing and no other one is playing.
pub fn between_songs(shown: Option<&Track>, next: Option<&Track>) -> bool {
    shown.is_some_and(|shown| next.is_none_or(|next| !next.playing && next.source != shown.source))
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
    fn progress_runs_only_while_playing() {
        let mut t = Track { end: 200, position: 50, at: 1000, playing: true, ..Default::default() };
        assert_eq!(t.progress(1050), Some(0.5));
        assert_eq!(t.progress(9000), Some(1.0));
        t.playing = false;
        assert_eq!(t.progress(1050), Some(0.25));
        t.end = 0;
        assert_eq!(t.progress(1050), None);
    }

    #[test]
    fn the_song_stays_while_the_next_one_loads() {
        let (shown, mut other) = (track("Spotify.exe", ""), track("Chrome", ""));
        assert!(between_songs(Some(&shown), None));
        assert!(between_songs(Some(&shown), Some(&other)));
        other.playing = true;
        assert!(!between_songs(Some(&shown), Some(&other)));
        assert!(!between_songs(Some(&shown), Some(&shown)));
        assert!(!between_songs(None, None));
    }

    #[test]
    fn players_are_told_apart() {
        assert_eq!(kind(&track("Chrome", "Album")), Kind::YouTubeMusic);
        assert_eq!(kind(&track("Chrome", "")), Kind::Browser);
        assert_eq!(kind(&track("com.github.th-ch.youtube-music", "")), Kind::YouTubeMusic);
        assert_eq!(kind(&track("Spotify.exe", "Album")), Kind::Spotify);
        assert_eq!(kind(&track("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify", "")), Kind::Spotify);
        assert_eq!(kind(&track("vlc.exe", "Album")), Kind::Other);
    }
}
