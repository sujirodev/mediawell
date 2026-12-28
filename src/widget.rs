//! The window drawn over the WinRust bar.
use crate::media::{self, Command, Media, Track};
use crate::theme::{self, Theme};
use std::sync::{Mutex, OnceLock, mpsc};
use std::time::Duration;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, Result, w};

const CLASS: PCWSTR = w!("ytmusic_bar");
const WM_TRACK: u32 = WM_APP + 1;
const TICK: usize = 1;
const QUIT: usize = 1;

// sizes at 100% scale
const WIDTH: i32 = 356;
const COVER: i32 = 28;
/// Room beside the well, and from the well's edge to the buttons.
const MARGIN: i32 = 6;
const PAD: i32 = MARGIN + 4;
const BUTTON: i32 = 32;
const DEFAULT_RIGHT: i32 = 420;

static TRACK: Mutex<Option<Track>> = Mutex::new(None);
static PICTURE: Mutex<Option<Vec<u8>>> = Mutex::new(None);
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
        SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(focus_moved), 0, 0, WINEVENT_OUTOFCONTEXT);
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
        let mut song = None;
        let mut reads = 0;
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
            let now = track.as_ref().map(|t| (t.title.clone(), t.artist.clone(), t.album.clone()));
            if now != song {
                song = now;
                reads = 5;
            }
            let mut changed = {
                let mut shown = TRACK.lock().unwrap();
                let changed = *shown != track;
                *shown = track;
                changed
            };
            // the cover arrives after the title, so a new song is read a few times
            if reads > 0 {
                reads -= 1;
                let picture = current.as_ref().and_then(|(session, _)| media::cover(session).ok());
                let mut shown = PICTURE.lock().unwrap();
                changed |= *shown != picture;
                *shown = picture;
            }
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

/// The bar rises above the widget when it gets the focus: go back on top at once, not at the next tick.
unsafe extern "system" fn focus_moved(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    unsafe {
        if let Ok(hwnd) = FindWindowW(CLASS, None) {
            place(hwnd);
        }
    }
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
    match (x * 96 / unsafe { GetDpiForWindow(hwnd) } as i32 - PAD).div_euclid(BUTTON) {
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

        let dc = CreateCompatibleDC(Some(window));
        let info = bitmap_info(width, height);
        let mut bits = std::ptr::null_mut();
        let Ok(bitmap) = CreateDIBSection(Some(window), &info, DIB_RGB_COLORS, &mut bits, None, 0) else {
            let _ = DeleteDC(dc);
            let _ = EndPaint(hwnd, &ps);
            return;
        };
        let old_bitmap = SelectObject(dc, bitmap.into());

        // the bar's own pixels, one column wide, stretched: matches any style and gradient
        let screen = GetDC(None);
        let _ = StretchBlt(dc, 0, 0, width, height, Some(screen), place.left - 1, place.top, 1, height, SRCCOPY);
        ReleaseDC(None, screen);

        let _ = GdiFlush(); // the pixels are touched directly
        let pixels = std::slice::from_raw_parts_mut(bits.cast::<[u8; 4]>(), (width * height) as usize);
        render(dc, pixels, width, height, dpi, &track, PICTURE.lock().unwrap().as_deref(), &theme::load());
        let _ = BitBlt(window, 0, 0, width, height, Some(dc), 0, 0, SRCCOPY);
        SelectObject(dc, old_bitmap);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(dc);
        let _ = EndPaint(hwnd, &ps);
    }
}

/// Draws the widget over the bar's background, which `pixels` (the bitmap behind `dc`) already holds.
#[allow(clippy::too_many_arguments)]
unsafe fn render(dc: HDC, pixels: &mut [[u8; 4]], width: i32, height: i32, dpi: i32, track: &Track, picture: Option<&[u8]>, theme: &Theme) {
    let px = |v: i32| v * dpi / 96;
    let [b, g, r, _] = pixels[(height / 2 * width) as usize];
    let back = brightness(u32::from_be_bytes([0, r, g, b]));
    let light = back > 128;
    sink(pixels, width, height, dpi as f32 / 96.0, light, theme.square);
    // a colour that cannot be read on this background (a see-through bar, a look not known here) gives way to a plain one
    let ink = |color: u32, plain: u32| if (brightness(color) - back).abs() < 60 { plain } else { color };
    let (strong, soft) = if light { (0x1a1a1a, 0x5c5c5c) } else { (0xffffff, 0xb0b0b0) };
    let (title_ink, artist_ink, icon_ink) = (ink(theme.text, strong), ink(theme.dim, soft), ink(theme.icon, strong));
    let font = HSTRING::from(theme.font.as_str());
    let font = PCWSTR(font.as_ptr());

    unsafe {
        SetBkMode(dc, TRANSPARENT);
        let play = if track.playing { "\u{e769}" } else { "\u{e768}" };
        for (i, icon) in ["\u{e892}", play, "\u{e893}"].into_iter().enumerate() {
            let left = px(PAD + BUTTON * i as i32);
            let area = RECT { left, top: 0, right: left + px(BUTTON), bottom: height };
            text(dc, icon, area, px(16), 400, w!("Segoe MDL2 Assets"), icon_ink, DT_CENTER);
        }
        let mut left = px(PAD + BUTTON * 3 + 6);
        if let Some(picture) = picture {
            let round = if theme.square { 0 } else { px(6) };
            draw_cover(dc, picture, left, (height - px(COVER)) / 2, px(COVER), round);
            left += px(COVER + 10);
        }
        let middle = height / 2;
        let right = width - px(PAD + 6);
        let title = RECT { left, top: middle - px(18), right, bottom: middle + px(1) };
        let artist = RECT { left, top: middle, right, bottom: middle + px(16) };
        text(dc, &track.title, title, px(14), 600, font, title_ink, DT_LEFT);
        text(dc, &track.artist, artist, px(12), 400, font, artist_ink, DT_LEFT);
    }
}

/// 0 to 255, of an RRGGBB colour.
fn brightness(color: u32) -> i32 {
    let [_, r, g, b] = color.to_be_bytes().map(i32::from);
    (r * 299 + g * 587 + b * 114) / 1000
}

fn bitmap_info(width: i32, height: i32) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height, // top row first
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    }
}

/// Draws a well sunk into the bar: a darker floor, the shadow its upper edge casts inside and a lit lower lip.
fn sink(pixels: &mut [[u8; 4]], width: i32, height: i32, scale: f32, light: bool, square: bool) {
    let (floor, shade, lip) = if light { (0.03, 0.12, 0.45) } else { (0.15, 0.35, 0.09) };
    let (half_w, half_h) = (width as f32 / 2.0 - MARGIN as f32 * scale, height as f32 / 2.0 - 5.0 * scale);
    let radius = if square { 0.0 } else { 8.0 * scale };
    // distance to the well's outline, negative inside
    let distance = |x: f32, y: f32| {
        let (dx, dy) = (x.abs() - half_w + radius, y.abs() - half_h + radius);
        dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - radius
    };
    for (i, pixel) in pixels.iter_mut().enumerate() {
        let x = (i as i32 % width) as f32 + 0.5 - width as f32 / 2.0;
        let y = (i as i32 / width) as f32 + 0.5 - height as f32 / 2.0;
        let outline = distance(x, y);
        let inside = (0.5 - outline).clamp(0.0, 1.0);
        let depth = (-distance(x, y - 2.0 * scale)).max(0.0) / (7.0 * scale);
        let shadow = inside * (floor + (1.0 - floor) * shade * (1.0 - depth).max(0.0).powi(2));
        let low = (0.5 + y / (2.0 * half_h)).clamp(0.0, 1.0); // 0 at the top of the well, 1 at the bottom
        let glow = (1.0 - (outline - 0.5).abs() / scale.max(1.0)).max(0.0) * lip * low * low;
        for channel in &mut pixel[..3] {
            let dark = *channel as f32 * (1.0 - shadow);
            *channel = (dark + (255.0 - dark) * glow).round() as u8;
        }
    }
}

unsafe fn draw_cover(dc: HDC, picture: &[u8], x: i32, y: i32, size: i32, round: i32) {
    unsafe {
        let side = media::COVER as i32;
        let info = bitmap_info(side, side);
        let corners = CreateRoundRectRgn(x, y, x + size + 1, y + size + 1, round, round);
        SelectClipRgn(dc, Some(corners));
        SetStretchBltMode(dc, HALFTONE);
        StretchDIBits(dc, x, y, size, size, 0, 0, side, side, Some(picture.as_ptr().cast()), &info, DIB_RGB_COLORS, SRCCOPY);
        SelectClipRgn(dc, None);
        let _ = DeleteObject(corners.into());
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn text(dc: HDC, text: &str, mut area: RECT, size: i32, weight: i32, face: PCWSTR, color: u32, align: DRAW_TEXT_FORMAT) {
    unsafe {
        let font = CreateFontW(-size, 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, face);
        let old = SelectObject(dc, font.into());
        SetTextColor(dc, COLORREF(color.swap_bytes() >> 8)); // GDI wants BBGGRR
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Every WinRust style in one picture: `cargo test preview -- --ignored`, then open target\preview.bmp.
    #[test]
    #[ignore = "writes a picture to look at"]
    fn preview() {
        // the styles' backgrounds, in the order of theme::STYLES
        let backs = [
            0x161618u32, 0x080b09, 0x111219, 0x101114, 0xf7f5f0, 0x1a070d, 0xc0c0c0, 0x263e5c, 0x12141a, 0xf3f3f3, 0x202020, 0x1e1e20, 0xfdf0f5, 0x061e22,
        ];
        let (dpi, width, height) = (144, WIDTH * 144 / 96, 72);
        let track = Track { title: "Canção de teste".into(), artist: "Artista de Teste".into(), playing: true, ..Default::default() };
        let cover: Vec<u8> = (0..media::COVER * media::COVER).flat_map(|i| [(i % 128) as u8 * 2, 90, (i / 128) as u8 * 2, 0]).collect();
        let rows = backs.len() as i32;
        let mut sheet: Vec<u8> = Vec::new();
        for (style, back) in theme::STYLES.iter().zip(backs) {
            let theme = theme::parse(|name| (name == "style.txt").then(|| style.0.to_string()), false);
            unsafe {
                let dc = CreateCompatibleDC(None);
                let mut bits = std::ptr::null_mut();
                let bitmap = CreateDIBSection(None, &bitmap_info(width, height), DIB_RGB_COLORS, &mut bits, None, 0).unwrap();
                let old = SelectObject(dc, bitmap.into());
                let pixels = std::slice::from_raw_parts_mut(bits.cast::<[u8; 4]>(), (width * height) as usize);
                pixels.fill(back.to_le_bytes());
                render(dc, pixels, width, height, dpi, &track, Some(&cover), &theme);
                let _ = GdiFlush();
                sheet.extend(std::slice::from_raw_parts(bits.cast::<u8>(), (width * height * 4) as usize));
                SelectObject(dc, old);
                let _ = DeleteObject(bitmap.into());
                let _ = DeleteDC(dc);
            }
        }
        let mut file = b"BM".to_vec();
        file.extend((54 + sheet.len() as u32).to_le_bytes());
        file.extend([0, 0, 0, 0, 54, 0, 0, 0, 40, 0, 0, 0]);
        file.extend(width.to_le_bytes());
        file.extend((-height * rows).to_le_bytes());
        file.extend([1, 0, 32, 0]);
        file.extend([0; 24]);
        file.extend(sheet);
        std::fs::write(concat!(env!("CARGO_MANIFEST_DIR"), r"\target\preview.bmp"), file).unwrap();
    }
}
