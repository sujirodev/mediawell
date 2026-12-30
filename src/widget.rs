//! The windows over the WinRust bars, one for each bar.
use crate::bars::{self, Bar};
use crate::draw::{self, Layout};
use crate::media::{self, Command, Kind, Media, Track};
use crate::menu::{self, Choice, From};
use crate::settings::Settings;
use crate::{player, startup, theme};
use std::cell::{Cell, RefCell};
use std::sync::{Mutex, OnceLock, mpsc};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, Result, w};

/// The hidden window that runs the program, and the ones on the bars.
const MAIN: PCWSTR = w!("mediawell");
const VIEW: PCWSTR = w!("mediawell_view");
/// TVWell's button. It makes room for this widget, except while this one is dragged: then it stands in the way.
const BUTTON: PCWSTR = w!("tvwell_view");
const WM_TRACK: u32 = WM_APP + 1;
const WM_MENU: u32 = WM_APP + 2;
const WM_REMOTE: u32 = WM_APP + 3;
const TICK: usize = 1;
/// How long a player may be missing before it counts as closed.
const CLOSED_AFTER: Duration = Duration::from_secs(5);

/// The commands that come from outside the widget: the word after `--do` and the key that goes with Ctrl+Alt.
const REMOTE: [(&str, VIRTUAL_KEY, &str, Command); 4] = [
    ("play", VK_DOWN, "Ctrl+Alt+Down", Command::Toggle),
    ("next", VK_RIGHT, "Ctrl+Alt+Right", Command::Next),
    ("previous", VK_LEFT, "Ctrl+Alt+Left", Command::Previous),
    ("mute", VK_UP, "Ctrl+Alt+Up", Command::Mute),
];

static TRACK: Mutex<Option<Track>> = Mutex::new(None);
static PICTURE: Mutex<Option<Vec<u8>>> = Mutex::new(None);
/// How many players there are, and which one is on show.
static PLACE: Mutex<(usize, usize)> = Mutex::new((0, 0));
/// The player the user went to: it stays, whatever the others do, until it closes.
static CHOSEN: Mutex<Option<String>> = Mutex::new(None);
/// A short text shown in place of the artist, and since when.
static NOTE: Mutex<Option<(String, Instant)>> = Mutex::new(None);
/// The setting, where the media thread can see it.
static PLAYERS: Mutex<Vec<Kind>> = Mutex::new(Vec::new());
static COMMANDS: OnceLock<mpsc::Sender<Command>> = OnceLock::new();

#[derive(Clone)]
struct View {
    hwnd: HWND,
    bar: Bar,
    spans: Vec<(i32, i32)>,
}

#[derive(Clone, Copy)]
struct Drag {
    from: i32,
    right: i32,
    moved: bool,
}

thread_local! {
    static VIEWS: RefCell<Vec<View>> = const { RefCell::new(Vec::new()) };
    static SETTINGS: RefCell<Settings> = RefCell::new(Settings::load());
    static DRAG: Cell<Option<Drag>> = const { Cell::new(None) };
    static MENU_OPEN: Cell<bool> = const { Cell::new(false) };
    static LAST_PLAYED: Cell<Option<Instant>> = const { Cell::new(None) };
}

pub fn close() {
    unsafe {
        if let Ok(hwnd) = FindWindowW(MAIN, None) {
            let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
}

/// Sends one of the `REMOTE` commands to the running program. False for an unknown word or when it is not running.
pub fn remote(word: &str) -> bool {
    let Some(index) = REMOTE.iter().position(|r| r.0 == word) else { return false };
    unsafe { FindWindowW(MAIN, None).and_then(|hwnd| PostMessageW(Some(hwnd), WM_REMOTE, WPARAM(index), LPARAM(0))).is_ok() }
}

/// Takes or gives back the shortcuts, as the settings say. Returns those another program already has.
fn set_hotkeys(hwnd: HWND) -> Vec<&'static str> {
    let on = SETTINGS.with_borrow(|s| s.hotkeys);
    let mut taken = Vec::new();
    for (id, (_, key, name, _)) in REMOTE.iter().enumerate() {
        unsafe {
            let _ = UnregisterHotKey(Some(hwnd), id as i32);
            if on && RegisterHotKey(Some(hwnd), id as i32, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, key.0 as u32).is_err() {
                taken.push(*name);
            }
        }
    }
    taken
}

/// `player`: part of a player's name to show instead of the chosen ones. `menu`: opens the menu, the way to the settings
/// while no widget is on the screen.
pub fn run(player: Option<String>, menu: bool) -> Result<()> {
    unsafe {
        if let Ok(running) = FindWindowW(MAIN, None) {
            if menu {
                let _ = AllowSetForegroundWindow(ASFW_ANY); // the menu needs the focus this new process has
                PostMessageW(Some(running), WM_MENU, WPARAM(0), LPARAM(0))?;
            }
            return Ok(());
        }
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)?;
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        for (name, proc) in [(MAIN, main_proc as unsafe extern "system" fn(_, _, _, _) -> _), (VIEW, view_proc)] {
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(proc),
                hInstance: instance,
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                lpszClassName: name,
                ..Default::default()
            });
        }
        let hwnd = CreateWindowExW(WS_EX_TOOLWINDOW, MAIN, w!("MediaWell"), WS_POPUP, 0, 0, 0, 0, None, None, Some(instance), None)?;
        *PLAYERS.lock().unwrap() = SETTINGS.with_borrow(|s| s.players.clone());
        watch(hwnd, player);
        set_hotkeys(hwnd);
        SetTimer(Some(hwnd), TICK, 1000, None);
        if menu {
            PostMessageW(Some(hwnd), WM_MENU, WPARAM(0), LPARAM(0))?;
        }
        SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(focus_moved), 0, 0, WINEVENT_OUTOFCONTEXT);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}

/// Media calls block, so they stay off the windows' thread.
fn watch(hwnd: HWND, player: Option<String>) {
    let (sender, receiver) = mpsc::channel();
    let _ = COMMANDS.set(sender);
    let hwnd = hwnd.0 as isize;
    std::thread::spawn(move || {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let mut media = None;
        let mut song = None;
        let mut reads = 0;
        let mut seen = Instant::now();
        let mut waiting = None;
        loop {
            if media.is_none() {
                media = Media::connect().ok();
            }
            let mut players = match media.as_ref().map(Media::tracks) {
                Some(Ok(tracks)) => {
                    let kinds = PLAYERS.lock().unwrap().clone();
                    media::players(tracks, |t| player.as_ref().map_or_else(|| kinds.contains(&media::kind(t)), |p| t.source.contains(p)))
                }
                _ => {
                    media = None;
                    Vec::new()
                }
            };
            let sources: Vec<String> = players.iter().map(|(_, t)| t.source.clone()).collect();
            let shown = TRACK.lock().unwrap().clone();
            let chosen = CHOSEN.lock().unwrap().clone();
            let tracks: Vec<&Track> = players.iter().map(|(_, t)| t).collect();
            let at = media::pick(&tracks, chosen.as_deref(), shown.as_ref().map(|t| t.source.as_str()));
            let left = chosen.as_ref().is_some_and(|c| !sources.contains(c));
            let current = at.map(|at| players.swap_remove(at));
            let track = current.as_ref().map(|(_, t)| t.clone());
            if seen.elapsed() < CLOSED_AFTER && (left || media::between_songs(shown.as_ref(), track.as_ref())) {
                std::thread::sleep(Duration::from_millis(200));
                continue;
            }
            seen = Instant::now();
            if left {
                *CHOSEN.lock().unwrap() = None;
            }
            // the cover of one player is not that of another
            let moved = shown.as_ref().map(|t| &t.source) != track.as_ref().map(|t| &t.source);
            if moved {
                *PICTURE.lock().unwrap() = None;
                *NOTE.lock().unwrap() = None;
                song = None;
            }
            let now = track.as_ref().map(|t| (t.title.clone(), t.artist.clone(), t.album.clone()));
            if now != song {
                song = now;
                reads = 5;
            }
            let mut changed = {
                let mut shown = TRACK.lock().unwrap();
                let changed = *shown != track;
                *shown = track;
                let place = (sources.len(), at.unwrap_or(0));
                std::mem::replace(&mut *PLACE.lock().unwrap(), place) != place || changed
            };
            // the cover arrives after the title, so a new song is read a few times
            if reads > 0 {
                reads -= 1;
                let picture = current.as_ref().and_then(|(session, _)| media::cover(session).ok());
                let mut shown = PICTURE.lock().unwrap();
                // the old one stays until the new one is there, or turns out not to exist
                if (picture.is_some() || reads == 0) && *shown != picture {
                    *shown = picture;
                    changed = true;
                }
            }
            let refresh = || {
                let _ = unsafe { PostMessageW(Some(HWND(hwnd as _)), WM_TRACK, WPARAM(0), LPARAM(0)) };
            };
            if changed {
                refresh();
            }
            let Some(command) = waiting.take().or_else(|| receiver.recv_timeout(Duration::from_secs(1)).ok()) else { continue };
            let Some((session, track)) = &current else { continue };
            let note = match command {
                Command::Volume(mut step) => {
                    // a turn of the wheel sends several at once
                    while waiting.is_none() {
                        match receiver.try_recv() {
                            Ok(Command::Volume(more)) => step += more,
                            Ok(other) => waiting = Some(other),
                            Err(_) => break,
                        }
                    }
                    player::change_volume(&track.source, step).ok().flatten().map(|level| format!("Volume {}%", (level * 100.0).round()))
                }
                Command::Mute => {
                    let mute = player::toggle_mute(&track.source).ok().flatten();
                    mute.map(|mute| if mute { "Muted" } else { "Sound on" }.to_string())
                }
                Command::Switch => {
                    let next = at.map_or(0, |at| (at + 1) % sources.len());
                    *CHOSEN.lock().unwrap() = sources.get(next).filter(|_| sources.len() > 1).cloned();
                    None
                }
                _ => {
                    let _ = media::run(session, track, command);
                    std::thread::sleep(Duration::from_millis(150)); // players take a moment to report the new state
                    None
                }
            };
            if let Some(note) = note {
                *NOTE.lock().unwrap() = Some((note, Instant::now()));
                refresh();
            }
        }
    });
}
/// The bar rises above the widget when it gets the focus: go back on top at once, not at the next tick.
unsafe extern "system" fn focus_moved(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    place_all();
}

unsafe extern "system" fn main_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER => {
            follow_bars();
            place_all();
        }
        WM_TRACK => place_all(),
        WM_MENU => show_menu(hwnd),
        WM_REMOTE | WM_HOTKEY => {
            if let Some((.., command)) = REMOTE.get(wp.0) {
                send(*command);
            }
        }
        WM_DESTROY => unsafe { PostQuitMessage(0) },
        _ => return unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
    LRESULT(0)
}

unsafe extern "system" fn view_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_PAINT => paint(hwnd),
            WM_LBUTTONDOWN => {
                if !matches!(hit(hwnd, lp), Hit::Button(_)) {
                    DRAG.set(Some(Drag { from: cursor().x, right: index_of(hwnd).map_or(0, right_of), moved: false }));
                    SetCapture(hwnd);
                }
            }
            WM_MOUSEMOVE => drag_to(hwnd, cursor().x),
            WM_LBUTTONUP => {
                let drag = DRAG.take();
                let _ = ReleaseCapture();
                if drag.is_some_and(|d| d.moved) {
                    keep_place(hwnd);
                } else {
                    match hit(hwnd, lp) {
                        Hit::Button(command) if drag.is_none() => send(command),
                        Hit::Line(part) if drag.is_some() => send(Command::Seek(part)),
                        Hit::Player if drag.is_some() => send(Command::Open),
                        Hit::Dots if drag.is_some() => send(Command::Switch),
                        _ => {}
                    }
                }
            }
            WM_MOUSEWHEEL => {
                if SETTINGS.with_borrow(|s| s.wheel) {
                    let turned = (wp.0 >> 16) as i16 as f32 / WHEEL_DELTA as f32;
                    send(Command::Volume(turned * 0.05));
                }
            }
            WM_RBUTTONUP => show_menu(hwnd),
            _ => return DefWindowProcW(hwnd, msg, wp, lp),
        }
        LRESULT(0)
    }
}

fn send(command: Command) {
    if let Some(commands) = COMMANDS.get() {
        let _ = commands.send(command);
    }
}

fn cursor() -> POINT {
    let mut point = POINT::default();
    let _ = unsafe { GetCursorPos(&mut point) };
    point
}

fn window_rect(hwnd: HWND) -> RECT {
    let mut area = RECT::default();
    let _ = unsafe { GetWindowRect(hwnd, &mut area) };
    area
}

enum Hit {
    Button(Command),
    Line(f64),
    Player,
    Dots,
}

fn hit(hwnd: HWND, lp: LPARAM) -> Hit {
    let (x, y) = ((lp.0 & 0xffff) as i16 as i32, (lp.0 >> 16 & 0xffff) as i16 as i32);
    let area = window_rect(hwnd);
    let dpi = unsafe { GetDpiForWindow(hwnd) } as i32;
    let picture = PICTURE.lock().unwrap().is_some() || TRACK.lock().unwrap().as_ref().is_some_and(Track::on_tv);
    let players = PLACE.lock().unwrap().0;
    let layout = Layout::new(area.right - area.left, area.bottom - area.top, dpi, picture, players, &SETTINGS.with_borrow(Settings::clone));
    let commands = [Command::Previous, Command::Toggle, Command::Next];
    if let Some((_, command)) = layout.buttons.iter().zip(commands).find(|(b, _)| (b.left..b.right).contains(&x)) {
        return Hit::Button(command);
    }
    if layout.dots.is_some_and(|d| x >= d.left) {
        return Hit::Dots;
    }
    let can_seek = TRACK.lock().unwrap().as_ref().is_some_and(|t| t.can_seek && t.end > t.start);
    if let (true, Some(line)) = (can_seek, layout.words.and_then(|w| w.line)) {
        // the line is thin: a little above it counts too
        if y >= line.top - 4 * dpi / 96 && (line.left..line.right).contains(&x) {
            return Hit::Line((x - line.left) as f64 / (line.right - line.left) as f64);
        }
    }
    Hit::Player
}

fn index_of(hwnd: HWND) -> Option<usize> {
    VIEWS.with_borrow(|v| v.iter().position(|v| v.hwnd == hwnd))
}

/// Next to the clock and the tray until the user moves it.
fn right_of(index: usize) -> i32 {
    SETTINGS.with_borrow(|s| s.right.get(index).copied().unwrap_or(0))
}

fn set_right(index: usize, right: i32) {
    SETTINGS.with_borrow_mut(|s| {
        if s.right.len() <= index {
            s.right.resize(index + 1, 0);
        }
        s.right[index] = right;
    });
}

fn drag_to(hwnd: HWND, x: i32) {
    let (Some(mut drag), Some(index)) = (DRAG.get(), index_of(hwnd)) else { return };
    let dpi = unsafe { GetDpiForWindow(hwnd) } as i32;
    drag.moved |= (x - drag.from).abs() > 4 * dpi / 96;
    DRAG.set(Some(drag));
    if drag.moved {
        set_right(index, drag.right + (drag.from - x) * 96 / dpi);
        place_all();
    }
}

/// Saves where the widget really is, which may not be where the cursor went.
fn keep_place(hwnd: HWND) {
    let Some(index) = index_of(hwnd) else { return };
    let bar = VIEWS.with_borrow(|v| v[index].bar);
    set_right(index, (bar.area.right - window_rect(hwnd).right) * 96 / bar.dpi);
    SETTINGS.with_borrow(Settings::save);
}

/// One window for each bar, and the free room of each bar as it is now.
fn follow_bars() {
    let bars = bars::find();
    while VIEWS.with_borrow(Vec::len) > bars.len() {
        if let Some(view) = VIEWS.with_borrow_mut(Vec::pop) {
            let _ = unsafe { DestroyWindow(view.hwnd) };
        }
    }
    for (index, bar) in bars.into_iter().enumerate() {
        let spans = if showing() { bars::free_spans(&bar) } else { Vec::new() };
        let known = VIEWS.with_borrow_mut(|v| v.get_mut(index).map(|v| (v.bar, v.spans) = (bar, spans.clone())).is_some());
        if !known && let Some(hwnd) = new_view() {
            VIEWS.with_borrow_mut(|v| v.push(View { hwnd, bar, spans }));
        }
    }
}

fn buttons() -> Vec<RECT> {
    let mut found = Vec::new();
    let mut last = None;
    while let Ok(hwnd) = unsafe { FindWindowExW(None, last, BUTTON, None) } {
        if unsafe { IsWindowVisible(hwnd) }.as_bool() {
            found.push(window_rect(hwnd));
        }
        last = Some(hwnd);
    }
    found
}

fn new_view() -> Option<HWND> {
    let ex = WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE;
    unsafe {
        let instance: HINSTANCE = GetModuleHandleW(None).ok()?.into();
        CreateWindowExW(ex, VIEW, w!("MediaWell"), WS_POPUP, 0, 0, 0, 0, None, None, Some(instance), None).ok()
    }
}

/// Whether there is a song to show: one that plays, or that has not been paused for long.
fn showing() -> bool {
    let Some(playing) = TRACK.lock().unwrap().as_ref().map(|t| t.playing) else {
        LAST_PLAYED.set(None);
        return false;
    };
    if playing || LAST_PLAYED.get().is_none() {
        LAST_PLAYED.set(Some(Instant::now()));
    }
    let after = SETTINGS.with_borrow(|s| s.hide_after);
    let on = after == 0 || LAST_PLAYED.get().is_some_and(|t| t.elapsed().as_secs() < after);
    if !on {
        *CHOSEN.lock().unwrap() = None; // or a paused player would hide one that plays
    }
    on
}

fn place_all() {
    if MENU_OPEN.get() {
        return; // the widget would go over its own menu
    }
    let showing = showing();
    // a copy: moving a window can bring us back here
    let settings = SETTINGS.with_borrow(Settings::clone);
    let views = VIEWS.with_borrow(Vec::clone);
    let count = views.len();
    for (index, view) in views.into_iter().enumerate() {
        if !(showing && settings.shows_on(index, count) && place(&view, right_of(index))) {
            let _ = unsafe { ShowWindow(view.hwnd, SW_HIDE) };
        }
    }
}

/// Whether this is a widget of MediaWell or TVWell. One beside the bar's free room, or this very one while it is dragged,
/// does not mean that something covers the bar.
fn is_widget(hwnd: HWND) -> bool {
    let mut name = [0u16; 32];
    let length = unsafe { GetClassNameW(hwnd, &mut name) } as usize;
    ["mediawell_view", "tvwell_view"].contains(&String::from_utf16_lossy(&name[..length]).as_str())
}

/// Puts the window in the free room of its bar. False when there is none or something covers the bar.
fn place(view: &View, right: i32) -> bool {
    let Bar { hwnd: bar, area, dpi } = view.bar;
    let px = |v: i32| v * dpi / 96;
    let wanted = area.right - area.left - px(right);
    let mut spans = view.spans.clone();
    if DRAG.get().is_some() {
        for button in buttons().iter().filter(|b| b.top < area.bottom && b.bottom > area.top) {
            spans = bars::without(&spans, button.left - area.left - px(8), button.right - area.left + px(8));
        }
    }
    let Some((left, width)) = bars::fit(&spans, wanted, px(draw::width(SETTINGS.with_borrow(|s| s.size), PLACE.lock().unwrap().0)), px(draw::LEAST_WIDTH)) else { return false };
    let x = area.left + left.max(1);
    let beside = POINT { x: x - 1, y: (area.top + area.bottom) / 2 };
    unsafe {
        let there = GetAncestor(WindowFromPoint(beside), GA_ROOT);
        if !IsWindowVisible(bar).as_bool() || there != bar && !is_widget(there) {
            return false;
        }
        let flags = SWP_NOACTIVATE | SWP_SHOWWINDOW;
        let _ = SetWindowPos(view.hwnd, Some(HWND_TOPMOST), x, area.top, width, area.bottom - area.top, flags);
        let _ = InvalidateRect(Some(view.hwnd), None, false);
    }
    true
}

unsafe fn paint(hwnd: HWND) {
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let window = BeginPaint(hwnd, &mut ps);
        let track = TRACK.lock().unwrap().clone().unwrap_or_default();
        let place = window_rect(hwnd);
        let (width, height) = (place.right - place.left, place.bottom - place.top);
        let dpi = GetDpiForWindow(hwnd) as i32;

        let dc = CreateCompatibleDC(Some(window));
        let mut bits = std::ptr::null_mut();
        let info = draw::bitmap_info(width, height);
        if let Ok(bitmap) = CreateDIBSection(Some(window), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
            let old = SelectObject(dc, bitmap.into());
            // the bar's own pixels, one column wide, stretched: matches any style and gradient
            let screen = GetDC(None);
            let _ = StretchBlt(dc, 0, 0, width, height, Some(screen), place.left - 1, place.top, 1, height, SRCCOPY);
            ReleaseDC(None, screen);
            let _ = GdiFlush(); // the pixels are touched directly
            let pixels = std::slice::from_raw_parts_mut(bits.cast::<[u8; 4]>(), (width * height) as usize);
            let note = NOTE.lock().unwrap().clone().filter(|(_, since)| since.elapsed() < Duration::from_secs(2)).map(|n| n.0);
            let picture = PICTURE.lock().unwrap();
            draw::render(dc, pixels, width, height, dpi, &track, note.as_deref(), now(), picture.as_deref(), &theme::load(), *PLACE.lock().unwrap(), &SETTINGS.with_borrow(Settings::clone));
            let _ = BitBlt(window, 0, 0, width, height, Some(dc), 0, 0, SRCCOPY);
            SelectObject(dc, old);
            let _ = DeleteObject(bitmap.into());
        }
        let _ = DeleteDC(dc);
        let _ = EndPaint(hwnd, &ps);
    }
}

/// The clock the media timeline uses: units of 100 ns since 1601.
fn now() -> i64 {
    let since_1970 = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    (since_1970.as_nanos() / 100) as i64 + 116_444_736_000_000_000
}

/// `hwnd` is a widget or the hidden main window.
fn show_menu(hwnd: HWND) {
    if MENU_OPEN.get() {
        return;
    }
    let at = cursor();
    let widget = index_of(hwnd);
    let area = widget.map_or(RECT { left: at.x, top: at.y, right: at.x, bottom: at.y }, |_| window_rect(hwnd));
    let settings = SETTINGS.with_borrow(Settings::clone);
    let count = VIEWS.with_borrow(Vec::len);
    let from = match widget {
        None => From::Program,
        Some(_) if (0..count).filter(|i| settings.shows_on(*i, count)).count() > 1 => From::Widget,
        Some(_) => From::LastWidget,
    };
    let index = widget.unwrap_or(0);
    MENU_OPEN.set(true);
    let choice = menu::ask(hwnd, area, at.x, &settings, from);
    MENU_OPEN.set(false);
    match choice {
        Some(Choice::Set(change)) => SETTINGS.with_borrow_mut(change),
        Some(Choice::Hide) => SETTINGS.with_borrow_mut(|s| {
            if s.hidden.contains(&index) {
                s.hidden.clear(); // it was here only because every bar was hidden
            }
            s.hidden.push(index);
        }),
        Some(Choice::ResetPlace) => set_right(index, 0),
        Some(Choice::Startup) => {
            if let Err(error) = startup::set(!startup::is_on()) {
                let text = HSTRING::from(format!("Could not change starting with WinRust.\n\n{error}"));
                unsafe { MessageBoxW(Some(hwnd), &text, w!("MediaWell"), MB_ICONERROR) };
            }
        }
        Some(Choice::Quit) => return close(),
        None => {}
    }
    if choice.is_some() {
        if SETTINGS.with_borrow(|s| s.hotkeys) != settings.hotkeys && let Ok(main) = unsafe { FindWindowW(MAIN, None) } {
            let taken = set_hotkeys(main);
            if !taken.is_empty() {
                let text = HSTRING::from(format!("Another program already uses: {}", taken.join(", ")));
                unsafe { MessageBoxW(Some(hwnd), &text, w!("MediaWell"), MB_ICONWARNING) };
            }
        }
        SETTINGS.with_borrow(Settings::save);
        *PLAYERS.lock().unwrap() = SETTINGS.with_borrow(|s| s.players.clone());
    }
    place_all();
}
