//! The right-click menu.
use crate::media::Kind;
use crate::settings::{Settings, Size};
use crate::startup;
use windows::Win32::Foundation::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, Result};

#[derive(Clone, Copy)]
pub enum Choice {
    Set(fn(&mut Settings)),
    /// These two are about the bar whose widget was clicked.
    Hide,
    ResetPlace,
    Startup,
    Quit,
}

struct Builder {
    /// What each item does; its id is its place here plus one.
    choices: Vec<Choice>,
}

impl Builder {
    fn item(&mut self, menu: HMENU, text: &str, checked: bool, choice: Choice) -> Result<()> {
        self.choices.push(choice);
        let flags = if checked { MF_STRING | MF_CHECKED } else { MF_STRING };
        unsafe { AppendMenuW(menu, flags, self.choices.len(), &HSTRING::from(text)) }
    }

    fn group(&mut self, menu: HMENU, text: &str, items: &[(&str, bool, Choice)]) -> Result<()> {
        unsafe {
            let group = CreatePopupMenu()?;
            AppendMenuW(menu, MF_POPUP, group.0 as usize, &HSTRING::from(text))?;
            items.iter().try_for_each(|&(text, checked, choice)| self.item(group, text, checked, choice))
        }
    }
}

/// Whose menu it is.
#[derive(Clone, Copy, PartialEq)]
pub enum From {
    /// The program itself: no widget was clicked.
    Program,
    Widget,
    /// The only widget on the screens.
    LastWidget,
}

/// Shows the menu beside `area`, the widget's place, and waits for a choice.
pub fn ask(owner: HWND, area: RECT, x: i32, settings: &Settings, from: From) -> Option<Choice> {
    unsafe {
        let menu = CreatePopupMenu().ok()?;
        let mut builder = Builder { choices: Vec::new() };
        let chosen = fill(&mut builder, menu, settings, from).ok().map(|_| {
            // never over the bar: it may come to the front too
            let around = TPMPARAMS { cbSize: size_of::<TPMPARAMS>() as u32, rcExclude: area };
            let flags = (TPM_RETURNCMD | TPM_BOTTOMALIGN | TPM_VERTICAL).0;
            let _ = SetForegroundWindow(owner); // otherwise a click elsewhere does not close the menu
            TrackPopupMenuEx(menu, flags, x.clamp(area.left, area.right), area.top, owner, Some(&around)).0 as usize
        });
        let _ = DestroyMenu(menu);
        builder.choices.get(chosen?.checked_sub(1)?).copied()
    }
}

fn fill(b: &mut Builder, menu: HMENU, s: &Settings, from: From) -> Result<()> {
    use Choice::{Hide, Quit, ResetPlace, Set, Startup};
    b.group(menu, "Mostrar", &[
        ("Capa", s.cover, Set(|s| s.cover = !s.cover)),
        ("Artista", s.artist, Set(|s| s.artist = !s.artist)),
        ("Linha de progresso", s.line, Set(|s| s.line = !s.line)),
    ])?;
    b.group(menu, "Tamanho", &[
        ("Compacto (só botões)", s.size == Size::Compact, Set(|s| s.size = Size::Compact)),
        ("Médio", s.size == Size::Medium, Set(|s| s.size = Size::Medium)),
        ("Completo", s.size == Size::Full, Set(|s| s.size = Size::Full)),
    ])?;
    b.group(menu, "Relevo", &[
        ("Nenhum", s.relief == 0, Set(|s| s.relief = 0)),
        ("Discreto", s.relief == 1, Set(|s| s.relief = 1)),
        ("Forte", s.relief == 2, Set(|s| s.relief = 2)),
    ])?;
    b.group(menu, "Sumir quando pausado", &[
        ("Nunca", s.hide_after == 0, Set(|s| s.hide_after = 0)),
        ("Após 30 segundos", s.hide_after == 30, Set(|s| s.hide_after = 30)),
        ("Após 1 minuto", s.hide_after == 60, Set(|s| s.hide_after = 60)),
        ("Após 5 minutos", s.hide_after == 300, Set(|s| s.hide_after = 300)),
    ])?;
    b.group(menu, "Roda do mouse", &[
        ("Desligada", !s.wheel, Set(|s| s.wheel = false)),
        ("Volume do player", s.wheel, Set(|s| s.wheel = true)),
    ])?;
    b.group(menu, "Mostrar música de", &[
        ("YouTube Music", s.players.contains(&Kind::YouTubeMusic), Set(|s| s.toggle(Kind::YouTubeMusic))),
        ("YouTube e outros sites", s.players.contains(&Kind::Browser), Set(|s| s.toggle(Kind::Browser))),
        ("Spotify", s.players.contains(&Kind::Spotify), Set(|s| s.toggle(Kind::Spotify))),
        ("Outros programas", s.players.contains(&Kind::Other), Set(|s| s.toggle(Kind::Other))),
    ])?;
    let here = [("Voltar à posição padrão", false, ResetPlace), ("Esconder nesta barra", false, Hide)];
    match from {
        From::Program => {}
        From::Widget => b.group(menu, "Nesta barra", &here)?,
        From::LastWidget => b.group(menu, "Nesta barra", &here[..1])?,
    }
    if !s.hidden.is_empty() {
        b.item(menu, "Mostrar em todas as barras", false, Set(|s| s.hidden.clear()))?;
    }
    unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, None)? };
    b.item(menu, "Atalhos de teclado (Ctrl+Alt+setas)", s.hotkeys, Set(|s| s.hotkeys = !s.hotkeys))?;
    b.item(menu, "Iniciar com o WinRust", startup::is_on(), Startup)?;
    b.item(menu, "Fechar YTMusic Bar", false, Quit)
}
