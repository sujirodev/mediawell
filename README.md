# MediaWell

A now-playing widget and media controls that sit in the [WinRust](https://github.com/Lemxy/WinRust) taskbar.

![The widget in the taskbar: buttons, cover, title, artist and progress](docs/widget.png)

It reads what is playing from the Windows media controls, so there is no account to connect and no browser extension to install. It does not go online.

## Features

- Previous, play / pause and next, with the album cover, title, artist and a progress line you can click.
- Works with YouTube Music, YouTube and other sites, Spotify and other players that use the Windows media controls. You pick which ones.
- One widget on the bar of each monitor. It keeps clear of the icons and shrinks when there is little room.
- Follows your WinRust style: colors, font, corners, and light or dark.
- A click on the cover opens the player. In a browser it goes to the YouTube Music tab.
- Media commands in the WinRust search, and optional global shortcuts.
- About 3 MB of private memory.

![The widget in the 14 WinRust styles](docs/styles.png)

## Requirements

- Windows 11 and WinRust with `topbar` and `rust-search`
- To build: [Rust](https://rustup.rs) with the Visual Studio C++ build tools

## Install

```powershell
cargo build --release
.\target\release\mediawell.exe
```

The menu opens with the program: check **Start with WinRust**. This copies the program to `%LOCALAPPDATA%\mediawell` and adds a mod to `%APPDATA%\WinRust\mods`. Uncheck it to remove the mod.

To update, close the widget, open the new version, then uncheck and check the option again.

## Usage

| Action | Result |
|---|---|
| Click the cover or the title | Open the player |
| Click the progress line | Jump to that point |
| Turn the mouse wheel | Change the player's volume |
| Drag the title | Move the widget; each bar keeps its own position |
| Right-click | Settings |
| Open the program again | Settings, even when nothing is playing |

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

```powershell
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
