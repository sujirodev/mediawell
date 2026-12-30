//! What the user chose, in %LOCALAPPDATA%\mediawell\settings.txt, one `name=value` per line.
use crate::media::Kind;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Size {
    /// Only the buttons.
    Compact,
    Medium,
    Full,
}

const SIZES: [(&str, Size); 3] = [("compact", Size::Compact), ("medium", Size::Medium), ("full", Size::Full)];

/// `Kind::Tv` has a line of its own: a file from before it existed says nothing about it, which must not hide the TV.
const KINDS: [(&str, Kind); 4] =
    [("youtube_music", Kind::YouTubeMusic), ("browser", Kind::Browser), ("spotify", Kind::Spotify), ("other", Kind::Other)];

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub cover: bool,
    pub artist: bool,
    /// The progress line.
    pub line: bool,
    pub size: Size,
    /// How deep the well looks: 0 flat, 1 subtle, 2 strong.
    pub relief: u8,
    /// Seconds paused before the widget leaves; 0 = it stays.
    pub hide_after: u64,
    /// The mouse wheel changes the player's volume.
    pub wheel: bool,
    /// The global shortcuts, see `widget::REMOTE`.
    pub hotkeys: bool,
    /// The players it shows.
    pub players: Vec<Kind>,
    /// Distance of the widget from the right edge of each bar at 100% scale, the main bar first.
    pub right: Vec<i32>,
    /// The bars without a widget, 0 = the main one.
    pub hidden: Vec<usize>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            cover: true,
            artist: true,
            line: true,
            size: Size::Full,
            relief: 1,
            hide_after: 0,
            wheel: true,
            hotkeys: false,
            players: KINDS.map(|(_, kind)| kind).into_iter().chain([Kind::Tv]).collect(),
            right: Vec::new(),
            hidden: Vec::new(),
        }
    }
}

impl Settings {
    pub fn load() -> Self {
        Self::parse(&file().and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default())
    }

    pub fn save(&self) {
        if let Some(file) = file() {
            let _ = std::fs::create_dir_all(file.parent().unwrap());
            let _ = std::fs::write(file, self.text());
        }
    }

    /// Whether bar `index` of `count` shows the widget. With all of them hidden (a screen was unplugged) all show it:
    /// its menu is the only way back.
    pub fn shows_on(&self, index: usize, count: usize) -> bool {
        !self.hidden.contains(&index) || (0..count).all(|i| self.hidden.contains(&i))
    }

    pub fn toggle(&mut self, kind: Kind) {
        if self.players.contains(&kind) {
            self.players.retain(|k| *k != kind);
        } else {
            self.players.push(kind);
        }
    }

    fn parse(text: &str) -> Self {
        let mut s = Self::default();
        let mut tv = true;
        for (name, value) in text.lines().filter_map(|l| l.split_once('=')) {
            let value = value.trim();
            let on = value != "0";
            match name.trim() {
                "cover" => s.cover = on,
                "artist" => s.artist = on,
                "line" => s.line = on,
                "size" => s.size = SIZES.iter().find(|(name, _)| *name == value).map_or(s.size, |(_, size)| *size),
                "relief" => s.relief = value.parse().ok().filter(|r| *r <= 2).unwrap_or(s.relief),
                "hide_after" => s.hide_after = value.parse().unwrap_or(s.hide_after),
                "wheel" => s.wheel = on,
                "hotkeys" => s.hotkeys = on,
                "players" => s.players = KINDS.iter().filter(|(name, _)| value.split(',').any(|v| v.trim() == *name)).map(|(_, kind)| *kind).collect(),
                "tv" => tv = on,
                "right" => s.right = list(value),
                "hidden" => s.hidden = list(value),
                _ => {}
            }
        }
        s.players.retain(|k| *k != Kind::Tv);
        if tv {
            s.players.push(Kind::Tv);
        }
        s
    }

    fn text(&self) -> String {
        let players: Vec<&str> = KINDS.iter().filter(|(_, kind)| self.players.contains(kind)).map(|(name, _)| *name).collect();
        let size = SIZES.iter().find(|(_, size)| *size == self.size).unwrap().0;
        [
            ("cover", (self.cover as u8).to_string()),
            ("artist", (self.artist as u8).to_string()),
            ("line", (self.line as u8).to_string()),
            ("size", size.to_string()),
            ("relief", self.relief.to_string()),
            ("hide_after", self.hide_after.to_string()),
            ("wheel", (self.wheel as u8).to_string()),
            ("hotkeys", (self.hotkeys as u8).to_string()),
            ("players", players.join(",")),
            ("tv", (self.players.contains(&Kind::Tv) as u8).to_string()),
            ("right", join(&self.right)),
            ("hidden", join(&self.hidden)),
        ]
        .map(|(name, value)| format!("{name}={value}\n"))
        .concat()
    }
}

fn list<T: std::str::FromStr>(text: &str) -> Vec<T> {
    text.split(',').filter_map(|v| v.trim().parse().ok()).collect()
}

fn join<T: ToString>(values: &[T]) -> String {
    values.iter().map(T::to_string).collect::<Vec<_>>().join(",")
}

fn file() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("mediawell").join("settings.txt"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let settings = Settings {
            cover: false,
            artist: false,
            line: false,
            size: Size::Medium,
            relief: 2,
            hide_after: 30,
            wheel: false,
            hotkeys: true,
            players: vec![Kind::Browser, Kind::Spotify],
            right: vec![420, 0],
            hidden: vec![1],
        };
        assert_eq!(Settings::parse(&settings.text()), settings);
        let old = Settings::parse("players=spotify\n");
        assert_eq!(old.players, [Kind::Spotify, Kind::Tv]);
        assert_eq!(Settings::parse(&old.text()), old);
        assert_eq!(Settings::parse("hide_after=soon\nsize=huge\nrelief=9\njunk"), Settings::default());
    }

    #[test]
    fn one_bar_always_shows_it() {
        let mut settings = Settings { hidden: vec![1], ..Default::default() };
        assert!(settings.shows_on(0, 2) && !settings.shows_on(1, 2));
        settings.hidden = vec![0];
        assert!(settings.shows_on(0, 1)); // the other screen is gone
        assert!(!settings.shows_on(0, 2));
    }
}
