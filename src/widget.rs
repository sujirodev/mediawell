//! The window drawn over the WinRust bar.
use crate::media::{self, Command, Media, Track};
use std::sync::{Mutex, OnceLock, mpsc};
use std::time::Duration;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, Result, w};

const CLASS: PCWSTR = w!("ytmusic_bar");
const WM_TRACK: u32 = WM_APP + 1;
const TICK: usize = 1;
const QUIT: usize = 1;

// sizes at 100% scale
const WIDTH: i32 = 300;
const BUTTON: i32 = 32;
const DEFAULT_RIGHT: i32 = 420;

static TRACK: Mutex<Option<Track>> = Mutex::new(None);
static COMMANDS: OnceLock<mpsc::Sender<Command>> = OnceLock::new();
/// Distance from the right edge of the bar, at 100% scale.
static RIGHT: Mutex<i32> = Mutex::new(DEFAULT_RIGHT);
/// Cursor x and RIGHT when a drag began.
static DRAG: Mutex<Option<(i32, i32)>> = Mutex::new(None);

pub fn close() {
    unsafe {
        if let Ok(hwnd) = FindWindowW(CLASS, None) {
            let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
}

pub fn run(any: bool) -> Result<()> {
    unsafe {
        if FindWindowW(CLASS, None).is_ok() {
            return Ok(()); // already running
        }
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)?;
        *RIGHT.lock().unwrap() = load_right();
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        let class = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: instance,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassW(&class);
        let ex = WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE;
        let hwnd = CreateWindowExW(ex, CLASS, w!("YTMusic Bar"), WS_POPUP, 0, 0, 0, 0, None, None, Some(instance), None)?;
        watch(hwnd, any);
        SetTimer(Some(hwnd), TICK, 1000, None);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}

/// Media calls block, so they stay off the window's thread.
fn watch(hwnd: HWND, any: bool) {
    let (sender, receiver) = mpsc::channel();
    let _ = COMMANDS.set(sender);
    let hwnd = hwnd.0 as isize;
    std::thread::spawn(move || {
        let mut media = None;
        loop {
            if media.is_none() {
                media = Media::connect().ok();
            }
            let current = match media.as_ref().map(Media::tracks) {
                Some(Ok(tracks)) => media::pick(tracks, any),
                _ => {
                    media = None;
                    None
                }
            };
            let track = current.as_ref().map(|(_, t)| t.clone());
            let changed = {
                let mut shown = TRACK.lock().unwrap();
                let changed = *shown != track;
                *shown = track;
                changed
            };
            if changed {
                let _ = unsafe { PostMessageW(Some(HWND(hwnd as _)), WM_TRACK, WPARAM(0), LPARAM(0)) };
            }
            if let Ok(command) = receiver.recv_timeout(Duration::from_secs(1)) {
                if let Some((session, _)) = &current {
                    let _ = media::run(session, command);
                }
                std::thread::sleep(Duration::from_millis(150)); // players take a moment to report the new state
            }
        }
    });
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_TIMER | WM_TRACK => place(hwnd),
            WM_PAINT => paint(hwnd),
            WM_LBUTTONDOWN => {
                if button_at(hwnd, lp).is_none() {
                    *DRAG.lock().unwrap() = Some((cursor().x, *RIGHT.lock().unwrap()));
                    SetCapture(hwnd);
                }
            }
            WM_MOUSEMOVE => {
                let drag = *DRAG.lock().unwrap();
                if let Some((from, right)) = drag {
                    *RIGHT.lock().unwrap() = right + (from - cursor().x) * 96 / GetDpiForWindow(hwnd) as i32;
                    place(hwnd);
                }
            }
            WM_LBUTTONUP => {
                if DRAG.lock().unwrap().take().is_some() {
                    let _ = ReleaseCapture();
                    save_right(*RIGHT.lock().unwrap());
                } else if let (Some(command), Some(commands)) = (button_at(hwnd, lp), COMMANDS.get()) {
                    let _ = commands.send(command);
                }
            }
            WM_RBUTTONUP => menu(hwnd),
            WM_DESTROY => PostQuitMessage(0),
            _ => return DefWindowProcW(hwnd, msg, wp, lp),
        }
        LRESULT(0)
    }
}

fn cursor() -> POINT {
    let mut point = POINT::default();
    let _ = unsafe { GetCursorPos(&mut point) };
    point
}

fn button_at(hwnd: HWND, lp: LPARAM) -> Option<Command> {
    let x = (lp.0 & 0xffff) as i16 as i32;
    match x * 96 / unsafe { GetDpiForWindow(hwnd) } as i32 / BUTTON {
        0 => Some(Command::Previous),
        1 => Some(Command::Toggle),
        2 => Some(Command::Next),
        _ => None,
    }
}

/// Follows the bar; hides when there is no track or something covers the bar.
unsafe fn place(hwnd: HWND) {
    unsafe {
        let hide = || {
            let _ = ShowWindow(hwnd, SW_HIDE);
        };
        let Ok(bar) = FindWindowW(w!("topbar"), None) else { return hide() };
        let mut area = RECT::default();
        if TRACK.lock().unwrap().is_none() || !IsWindowVisible(bar).as_bool() || GetWindowRect(bar, &mut area).is_err() {
            return hide();
        }
        let dpi = GetDpiForWindow(bar) as i32;
        let (width, height) = (WIDTH * dpi / 96, area.bottom - area.top);
        let x = (area.right - *RIGHT.lock().unwrap() * dpi / 96 - width).clamp(area.left + 1, area.right - width);
        let beside = POINT { x: x - 1, y: area.top + height / 2 };
        if GetAncestor(WindowFromPoint(beside), GA_ROOT) != bar {
            return hide();
        }
        let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), x, area.top, width, height, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        let _ = InvalidateRect(Some(hwnd), None, false);
    }
}

unsafe fn paint(hwnd: HWND) {
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let window = BeginPaint(hwnd, &mut ps);
        let track = TRACK.lock().unwrap().clone().unwrap_or_default();
        let mut place = RECT::default();
        let _ = GetWindowRect(hwnd, &mut place);
        let (width, height) = (place.right - place.left, place.bottom - place.top);
        let dpi = GetDpiForWindow(hwnd) as i32;
        let px = |v: i32| v * dpi / 96;

        let dc = CreateCompatibleDC(Some(window));
        let bitmap = CreateCompatibleBitmap(window, width, height);
        let old_bitmap = SelectObject(dc, bitmap.into());

        // the bar's own pixels, one column wide, stretched: matches any style and gradient
        let screen = GetDC(None);
        let _ = StretchBlt(dc, 0, 0, width, height, Some(screen), place.left - 1, place.top, 1, height, SRCCOPY);
        ReleaseDC(None, screen);

        let back = GetPixel(dc, 0, height / 2).0;
        let light = (back & 0xff) + (back >> 8 & 0xff) + (back >> 16 & 0xff) > 382;
        let (strong, soft) = if light { (0x1a1a1a, 0x5c5c5c) } else { (0xffffff, 0xb0b0b0) };
        SetBkMode(dc, TRANSPARENT);

        let play = if track.playing { "\u{e769}" } else { "\u{e768}" };
        for (i, icon) in ["\u{e892}", play, "\u{e893}"].into_iter().enumerate() {
            let left = px(BUTTON * i as i32);
            let area = RECT { left, top: 0, right: left + px(BUTTON), bottom: height };
            text(dc, icon, area, px(16), 400, w!("Segoe MDL2 Assets"), strong, DT_CENTER);
        }
        let left = px(BUTTON * 3 + 8);
        let middle = height / 2;
        let title = RECT { left, top: middle - px(19), right: width, bottom: middle };
        let artist = RECT { left, top: middle, right: width, bottom: middle + px(17) };
        text(dc, &track.title, title, px(14), 600, w!("Segoe UI"), strong, DT_LEFT);
        text(dc, &track.artist, artist, px(12), 400, w!("Segoe UI"), soft, DT_LEFT);

        let _ = BitBlt(window, 0, 0, width, height, Some(dc), 0, 0, SRCCOPY);
        SelectObject(dc, old_bitmap);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(dc);
        let _ = EndPaint(hwnd, &ps);
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn text(dc: HDC, text: &str, mut area: RECT, size: i32, weight: i32, face: PCWSTR, color: u32, align: DRAW_TEXT_FORMAT) {
    unsafe {
        let font = CreateFontW(-size, 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, face);
        let old = SelectObject(dc, font.into());
        SetTextColor(dc, COLORREF(color));
        let mut chars: Vec<u16> = text.encode_utf16().collect();
        DrawTextW(dc, &mut chars, &mut area, align | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS);
        SelectObject(dc, old);
        let _ = DeleteObject(font.into());
    }
}

unsafe fn menu(hwnd: HWND) {
    unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        let _ = AppendMenuW(menu, MF_STRING, QUIT, w!("Fechar YTMusic Bar"));
        let at = cursor();
        let _ = SetForegroundWindow(hwnd); // otherwise a click elsewhere does not close the menu
        let chosen = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_BOTTOMALIGN, at.x, at.y, None, hwnd, None);
        let _ = DestroyMenu(menu);
        if chosen.0 as usize == QUIT {
            let _ = DestroyWindow(hwnd);
        }
    }
}

fn position_file() -> Option<std::path::PathBuf> {
    Some(std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("ytmusic-bar").join("position.txt"))
}

fn load_right() -> i32 {
    position_file().and_then(|f| std::fs::read_to_string(f).ok()).and_then(|s| s.trim().parse().ok()).unwrap_or(DEFAULT_RIGHT)
}

fn save_right(right: i32) {
    if let Some(file) = position_file() {
        let _ = std::fs::create_dir_all(file.parent().unwrap());
        let _ = std::fs::write(file, right.to_string());
    }
}
