# YTMusic Bar

Mostra o que está tocando no YouTube Music na barra do [WinRust](https://github.com/Lemxy/WinRust), com a capa do álbum, anterior, play/pause e próxima.

Lê a música pelos controles de mídia do Windows: não pede login nem precisa de extensão.

## Requisitos

- Windows 11 e WinRust com `topbar` e `rust-search`
- [Rust](https://rustup.rs) com as ferramentas C++ do Visual Studio, para compilar

## Instalar

```powershell
cargo build --release
.\target\release\ytmusic-bar.exe
```

O menu abre junto com o programa: marque **Iniciar com o WinRust**. Isso copia o programa para `%LOCALAPPDATA%\ytmusic-bar` e cria o mod em `%APPDATA%\WinRust\mods`. Desmarcar remove o mod.

Para atualizar, feche o widget, abra a versão nova, desmarque e marque a opção de novo.

## Usar

| Ação | Resultado |
|---|---|
| Clicar na capa ou no título | Abre o player; em um navegador, na aba do YouTube Music |
| Clicar na linha de progresso | Pula para aquele ponto |
| Girar a roda do mouse | Muda o volume do player (em um navegador, o volume dele todo) |
| Arrastar o título | Move o widget; cada barra guarda a sua posição |
| Botão direito | Configurações |
| Abrir o programa de novo | Configurações, mesmo sem música tocando |

Com **Iniciar com o WinRust** marcado, a busca (Win+S) também tem `YTMusic Bar: tocar ou pausar`, `próxima música`, `música anterior`, `ligar ou desligar o som`, `configurar` e `fechar`.

Os atalhos globais vêm desligados; ligue no menu:

| Atalho | Ação |
|---|---|
| Ctrl+Alt+Baixo | Tocar ou pausar |
| Ctrl+Alt+Direita | Próxima música |
| Ctrl+Alt+Esquerda | Música anterior |
| Ctrl+Alt+Cima | Ligar ou desligar o som do player |

O widget aparece na barra de cada monitor, desvia dos ícones, encolhe quando falta espaço e fica até o player ser fechado. No menu do botão direito dá para mudar o que aparece, o tamanho, o relevo, se some quando pausado, a roda do mouse, quais players mostrar e em quais barras. Tudo fica em `%LOCALAPPDATA%\ytmusic-bar\settings.txt`.

| Opção | Efeito |
|---|---|
| `--any` | Mostra qualquer player, não só o YouTube Music |
| `--player nome` | Mostra só o player com esse nome |
| `--status` | Lista o que o Windows informa estar tocando (use `cargo run -- --status`) |
| `--quiet` | Inicia sem abrir o menu |
| `--do play` | Manda um comando ao widget aberto: `play`, `next`, `previous` ou `mute` |
| `--close` | Fecha o widget |

## Limites

- O navegador informa o próprio nome, não o site. O widget reconhece o YouTube Music pelo álbum: faixas sem álbum contam como `YouTube e outros sites`, e outro site que informe o álbum conta como YouTube Music.
- Só em barras horizontais.

## Testar sem um player

```powershell
cargo run --example fake_player   # em um terminal
cargo run -- --quiet --player fake_player # em outro
```

As cores de texto de cada estilo seguem as do WinRust, para o widget combinar com a barra.

Projeto independente, sem vínculo com o Google, o YouTube ou o WinRust.

## Licença

[MIT](LICENSE)
