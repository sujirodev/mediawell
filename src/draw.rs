//! Draws the widget and says what is where in it.
use crate::media::{self, Track};
use crate::settings::{Settings, Size};
use crate::theme::Theme;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::core::{HSTRING, PCWSTR, w};

// sizes at 100% scale
/// Only the buttons.
pub const LEAST_WIDTH: i32 = PAD * 2 + BUTTON * 3;
const COVER: i32 = 28;
/// Room beside the well, and from the well's edge to the buttons.
const MARGIN: i32 = 6;
const PAD: i32 = MARGIN + 4;
const BUTTON: i32 = 32;

pub fn width(size: Size) -> i32 {
    match size {
        Size::Compact => LEAST_WIDTH,
        Size::Medium => 250,
        Size::Full => 356,
    }
}

pub struct Words {
    pub title: RECT,
    pub artist: Option<RECT>,
    pub line: Option<RECT>,
}

/// Where the parts are. Those that do not fit in a narrow widget are left out.
pub struct Layout {
    pub buttons: [RECT; 3],
    pub cover: Option<RECT>,
    pub words: Option<Words>,
}

impl Layout {
    pub fn new(width: i32, height: i32, dpi: i32, picture: bool, settings: &Settings) -> Self {
        let px = |v: i32| v * dpi / 96;
        let buttons = [0, 1, 2].map(|i| RECT { left: px(PAD + BUTTON * i), top: 0, right: px(PAD + BUTTON * (i + 1)), bottom: height });
        let mut left = px(PAD + BUTTON * 3 + 6);
        let top = (height - px(COVER)) / 2;
        let cover = RECT { left, top, right: left + px(COVER), bottom: top + px(COVER) };
        let cover = (picture && settings.cover && cover.right + px(PAD) <= width).then_some(cover);
        if cover.is_some() {
            left += px(COVER + 10);
        }
        let right = width - px(PAD + 6);
        let row = |top: i32, bottom: i32| RECT { left, top: height / 2 + px(top), right, bottom: height / 2 + px(bottom) };
        let words = (right - left >= px(40)).then(|| Words {
            title: if settings.artist { row(-19, -1) } else { row(-10, 9) },
            artist: settings.artist.then(|| row(-3, 13)),
            line: settings.line.then(|| row(14, 16)),
        });
        Self { buttons, cover, words }
    }
}

/// Draws the widget over the bar's background, which `pixels` (the bitmap behind `dc`) already holds.
#[allow(clippy::too_many_arguments)]
pub unsafe fn render(dc: HDC, pixels: &mut [[u8; 4]], width: i32, height: i32, dpi: i32, track: &Track, note: Option<&str>, now: i64, picture: Option<&[u8]>, theme: &Theme, settings: &Settings) {
    let px = |v: i32| v * dpi / 96;
    let [b, g, r, _] = pixels[(height / 2 * width) as usize];
    let back = brightness(u32::from_be_bytes([0, r, g, b]));
    let light = back > 128;
    let depth = [0.0, 1.0, 2.2][settings.relief as usize];
    sink(pixels, width, height, dpi as f32 / 96.0, light, theme.square, depth);
    // a colour that cannot be read on this background (a see-through bar, a look not known here) gives way to a plain one
    let ink = |color: u32, plain: u32| if (brightness(color) - back).abs() < 60 { plain } else { color };
    let (strong, soft) = if light { (0x1a1a1a, 0x5c5c5c) } else { (0xffffff, 0xb0b0b0) };
    let (title_ink, artist_ink, icon_ink) = (ink(theme.text, strong), ink(theme.dim, soft), ink(theme.icon, strong));
    let font = HSTRING::from(theme.font.as_str());
    let font = PCWSTR(font.as_ptr());

    unsafe {
        SetBkMode(dc, TRANSPARENT);
        let play = if track.playing { "\u{e769}" } else { "\u{e768}" };
        let layout = Layout::new(width, height, dpi, picture.is_some(), settings);
        for (icon, area) in ["\u{e892}", play, "\u{e893}"].into_iter().zip(layout.buttons) {
            text(dc, icon, area, px(16), 400, w!("Segoe MDL2 Assets"), icon_ink, DT_CENTER);
        }
        if let (Some(picture), Some(area)) = (picture, layout.cover) {
            draw_cover(dc, picture, area.left, area.top, area.right - area.left, if theme.square { 0 } else { px(6) });
        }
        if let Some(Words { title, artist, line }) = layout.words {
            let (first, second) = if artist.is_some() { (None, note) } else { (note, None) };
            text(dc, first.unwrap_or(&track.title), title, px(14), 600, font, title_ink, DT_LEFT);
            if let Some(artist) = artist {
                text(dc, second.unwrap_or(&track.artist), artist, px(12), 400, font, artist_ink, DT_LEFT);
            }
            if let (Some(part), Some(line)) = (track.progress(now), line) {
                let played = line.left + ((line.right - line.left) as f64 * part).round() as i32;
                bar(dc, line, blend([r, g, b], artist_ink));
                bar(dc, RECT { right: played, ..line }, theme.accent);
            }
        }
    }
}

unsafe fn bar(dc: HDC, area: RECT, color: u32) {
    unsafe {
        let brush = CreateSolidBrush(COLORREF(color.swap_bytes() >> 8));
        FillRect(dc, &area, brush);
        let _ = DeleteObject(brush.into());
    }
}

/// The background moved a third of the way to `color`.
fn blend(back: [u8; 3], color: u32) -> u32 {
    let [_, r, g, b] = color.to_be_bytes();
    let mix = |a: u8, b: u8| ((a as u16 * 2 + b as u16) / 3) as u8;
    u32::from_be_bytes([0, mix(back[0], r), mix(back[1], g), mix(back[2], b)])
}

/// 0 to 255, of an RRGGBB colour.
fn brightness(color: u32) -> i32 {
    let [_, r, g, b] = color.to_be_bytes().map(i32::from);
    (r * 299 + g * 587 + b * 114) / 1000
}

pub fn bitmap_info(width: i32, height: i32) -> BITMAPINFO {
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
fn sink(pixels: &mut [[u8; 4]], width: i32, height: i32, scale: f32, light: bool, square: bool, strength: f32) {
    let (floor, shade, lip) = if light { (0.03, 0.12, 0.45) } else { (0.15, 0.35, 0.09) };
    let [floor, shade, lip] = [floor, shade, lip].map(|v: f32| (v * strength).min(1.0));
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
        DrawTextW(dc, &mut chars, &mut area, align | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_NOCLIP | DT_END_ELLIPSIS);
        SelectObject(dc, old);
        let _ = DeleteObject(font.into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme;

    #[test]
    fn a_narrow_widget_keeps_its_buttons() {
        let full = Layout::new(width(Size::Full), 48, 96, true, &Settings::default());
        assert!(full.cover.is_some() && full.words.is_some());
        let least = Layout::new(width(Size::Compact), 48, 96, true, &Settings::default());
        assert!(least.cover.is_none() && least.words.is_none());
        assert!(least.buttons[2].right <= LEAST_WIDTH);
    }

    /// Every WinRust style in one picture: `cargo test preview -- --ignored`, then open target\preview.bmp.
    #[test]
    #[ignore = "writes a picture to look at"]
    fn preview() {
        // the styles' backgrounds, in the order of theme::STYLES
        let backs = [
            0x161618u32, 0x080b09, 0x111219, 0x101114, 0xf7f5f0, 0x1a070d, 0xc0c0c0, 0x263e5c, 0x12141a, 0xf3f3f3, 0x202020, 0x1e1e20, 0xfdf0f5, 0x061e22,
        ];
        let (dpi, width, height) = (144, super::width(Size::Full) * 144 / 96, 72);
        let track = Track { title: "Midnight Drive".into(), artist: "The Example Band".into(), end: 100, position: 40, ..Default::default() };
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
                render(dc, pixels, width, height, dpi, &track, None, 0, Some(&cover), &theme, &Settings::default());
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
