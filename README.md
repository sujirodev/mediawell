# YTMusic Bar

Mostra o que está tocando no YouTube Music na barra do [WinRust](https://github.com/Lemxy/WinRust), com a capa do álbum, anterior, play/pause e próxima.

Lê a música pelos controles de mídia do Windows: não pede login nem precisa de extensão.

## Requisitos

- Windows 11 e WinRust com `topbar` e `rust-search`
- [Rust](https://rustup.rs) com as ferramentas C++ do Visual Studio, para compilar

## Instalar

```powershell
cargo build --release
New-Item -ItemType Directory -Force "$env:LOCALAPPDATA\ytmusic-bar", "$env:APPDATA\WinRust\mods"
Copy-Item target\release\ytmusic-bar.exe "$env:LOCALAPPDATA\ytmusic-bar"
Copy-Item ytmusic-bar.txt "$env:APPDATA\WinRust\mods"
```

## Usar

- Arraste o título para mover o widget. A posição fica salva.
- Clique com o botão direito para fechar.

| Opção | Efeito |
|---|---|
| `--any` | Mostra qualquer player, não só o YouTube Music |
| `--status` | Lista o que o Windows informa estar tocando (use `cargo run -- --status`) |
| `--close` | Fecha o widget |

## Limites

- O navegador informa o próprio nome, não o site. O widget reconhece o YouTube Music pelo álbum, então faixas sem álbum podem não aparecer.
- Só na barra horizontal do monitor principal.

## Testar sem um player

```powershell
cargo run --example fake_player   # em um terminal
cargo run -- --any                # em outro
```

As cores de texto de cada estilo seguem as do WinRust, para o widget combinar com a barra.

Projeto independente, sem vínculo com o Google, o YouTube ou o WinRust.

## Licença

[MIT](LICENSE)
