# MediaWell

A now-playing widget and media controls that sit in the [WinRust](https://github.com/HuhDept/WinRust) taskbar.

![The widget in the taskbar: buttons, cover, title, artist and progress](docs/widget.png)

It reads what is playing from the Windows media controls, so there is no account to connect and no browser extension to install. It does not go online.

## Features

- Previous, play / pause and next, with the album cover, title, artist and a progress line you can click.
- Works with YouTube Music, YouTube and other sites, Spotify and other players that use the Windows media controls. You pick which ones.
- When more than one player is open, a dot for each: click them to go to the next one. The widget says where each song plays and stays on the player you picked until it closes.
- One widget on the bar of each monitor. It keeps clear of the icons and shrinks when there is little room.
- Follows your WinRust style: colors, font, corners, and light or dark.
- A click on the cover opens the player. In a browser it goes to the tab that plays the song.
- Shows and controls what plays on your TV too, [with TVWell](#with-tvwell).
- Media commands in the WinRust search, and optional global shortcuts.
- About 3 MB of private memory.

![The widget in the 14 WinRust styles](docs/styles.png)

## Tested players

All in Google Chrome:

- YouTube Music
- YouTube
- Spotify's web player

The Spotify app, other browsers and other players that use the Windows media controls should work too, but have not been tested yet. If you try one, [open an issue](https://github.com/sujirodev/mediawell/issues) and tell how it went.

All of them are shown from the start. To leave some out, use **Show music from** in the menu.

## Requirements

- Windows 11 and WinRust with `topbar` and `rust-search`
- 64-bit Windows (x64) for the ready-made program

## Install

1. Download `mediawell.exe` from the [latest release](https://github.com/sujirodev/mediawell/releases/latest).
2. Open it. The program is not signed, so Windows may warn you the first time.
3. The menu opens with the program: check **Start with WinRust**. This copies the program to `%LOCALAPPDATA%\mediawell` and adds a mod to `%APPDATA%\WinRust\mods`. Uncheck it to remove the mod.

The mod file alone is not enough: it only runs the program, so download the program first.

To update, close the widget, open the new version, then uncheck and check the option again.

## Usage

| Action | Result |
|---|---|
| Click the cover or the title | Open the player |
| Click the progress line | Jump to that point |
| Click the dots | Go to the next player |
| Turn the mouse wheel | Change the player's volume |
| Drag the title | Move the widget; each bar keeps its own position |
| Right-click | Settings |
| Open the program again | Settings, even when nothing is playing |

### With TVWell

[TVWell](https://github.com/sujirodev/tvwell) is a Google TV and Android TV remote for the WinRust taskbar. With both open, the TV is one more player here, with a dot of its own:

![A song in Chrome, and one on the TV](docs/players.png)

| Action | Result |
|---|---|
| Buttons and progress line | Control what plays on the TV |
| Turn the mouse wheel | Change the TV's volume |
| Click the title | Open or close the TV's remote |

There is nothing to set up: pair the TV in TVWell and play something. YouTube works; what other apps show depends on what they tell the TV, see [TVWell's limits](https://github.com/sujirodev/tvwell#known-limits). To leave the TV out, uncheck **Show music from > The TV (with TVWell)**.

Each one works without the other.

### Settings

![The right-click menu](docs/menu.png)

They are kept in `%LOCALAPPDATA%\mediawell\settings.txt`.

### Shortcuts and commands

Shortcuts are off until you turn them on in the menu. The commands are in the WinRust search (Win+S) once **Start with WinRust** is checked.

| Shortcut | Command | Result |
|---|---|---|
| Ctrl+Alt+Down | MediaWell: play or pause | Play or pause |
| Ctrl+Alt+Right | MediaWell: next song | Next song |
| Ctrl+Alt+Left | MediaWell: previous song | Previous song |
| Ctrl+Alt+Up | MediaWell: mute or unmute | Mute or unmute the player |

`MediaWell: settings` and `MediaWell: close` are there too.

### Command line

| Option | Result |
|---|---|
| `--quiet` | Start without opening the menu |
| `--do play` | Send a command to the running widget: `play`, `next`, `previous` or `mute` |
| `--player name` | Show only the player with this name |
| `--any` | Show any player |
| `--status` | List what Windows says is playing (use `cargo run -- --status`) |
| `--close` | Close the widget |

## Known limits

- A browser gives its own name, not the site's. MediaWell takes a song with an album for YouTube Music: songs without one count as "YouTube and other sites", and another site that names the album counts as YouTube Music.
- In a browser, the volume and mute act on the whole browser.
- Horizontal bars only.

## Development

You need [Rust](https://rustup.rs) with the Visual Studio C++ build tools.

```powershell
cargo build --release                           # target\release\mediawell.exe
cargo test
cargo run --example fake_player                 # in one terminal: plays silence with song details
cargo run -- --quiet --player fake_player       # in another
cargo test preview -- --ignored                 # draws every style to target\preview.bmp
```

Issues and pull requests are welcome.

## Credits

The text and accent colors of each style are WinRust's, so the widget matches the bar. The song in the images is made up.

MediaWell is an independent project, not affiliated with WinRust, Google, YouTube or Spotify.

## License

[MIT](LICENSE)
