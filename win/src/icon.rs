//! Tray icon drawn at runtime: one bold monochrome letter, V or E, following the taskbar theme.

use std::ffi::c_void;
use std::ptr::null_mut;

use windows_sys::Win32::Graphics::Gdi::{
    CreateBitmap, CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject, GdiFlush,
    SelectObject, SetBkMode, SetTextColor, TextOutW, ANTIALIASED_QUALITY, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, DIB_RGB_COLORS, FW_BOLD, HBITMAP,
    OUT_TT_PRECIS, TRANSPARENT,
};
use windows_sys::Win32::UI::HiDpi::{GetDpiForSystem, GetSystemMetricsForDpi};
use windows_sys::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, HICON, ICONINFO, SM_CXSMICON};

use vnkey_win::reg::{read_dword, wide};

const PERSONALIZE_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
const FONT_FACE: &str = "Segoe UI";

/// True when the taskbar uses the light theme, so the glyph must be dark.
pub fn taskbar_is_light() -> bool {
    read_dword(PERSONALIZE_KEY, "SystemUsesLightTheme") == Some(1)
}

/// Small-icon size in pixels for the current system DPI (16 at 100%, 24 at 150%).
pub fn tray_icon_size() -> i32 {
    // SAFETY: both calls only read system metrics.
    unsafe { GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForSystem()) }
}

/// A 32-bit top-down DIB section; `bits` points at width*height BGRA pixels.
fn create_dib(width: i32, height: i32) -> (HBITMAP, *mut u8) {
    let mut info: BITMAPINFO = unsafe { std::mem::zeroed() };
    info.bmiHeader = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: width,
        biHeight: -height,
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB,
        ..unsafe { std::mem::zeroed() }
    };
    let mut bits: *mut c_void = null_mut();
    // SAFETY: `info` describes a valid 32-bit DIB; Windows allocates and zero-fills the pixels.
    let bitmap = unsafe { CreateDIBSection(null_mut(), &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0) };
    (bitmap, bits.cast::<u8>())
}

/// Cap height of the letter as a fraction of the icon size: large and bold, so it reads as well
/// as the system's own tray glyphs.
const LETTER_HEIGHT: f32 = 0.8;
/// Cap height of Segoe UI Bold as a fraction of the em size.
const CAP_HEIGHT_PER_EM: f32 = 0.7;

/// Renders `letter` in Segoe UI Bold and returns its anti-aliased coverage (0-255), centred on its ink.
pub fn render_letter(letter: char, size: i32) -> Vec<u8> {
    let em = (size as f32 * LETTER_HEIGHT / CAP_HEIGHT_PER_EM).round() as i32;
    // Draw on a canvas twice the icon size so no stroke is clipped, then crop to the ink.
    let canvas = size * 2;
    let (bitmap, bits) = create_dib(canvas, canvas);
    let text = [letter as u16];
    // SAFETY: GDI objects are created, selected, used and released in this block only.
    let pixels = unsafe {
        let dc = CreateCompatibleDC(null_mut());
        let font = CreateFontW(
            -em, 0, 0, 0, FW_BOLD as i32, 0, 0, 0, DEFAULT_CHARSET as u32, OUT_TT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32, ANTIALIASED_QUALITY as u32, DEFAULT_PITCH as u32, wide(FONT_FACE).as_ptr(),
        );
        let old_bitmap = SelectObject(dc, bitmap);
        let old_font = SelectObject(dc, font);
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, 0x00FF_FFFF);
        TextOutW(dc, size / 2, size / 4, text.as_ptr(), 1);
        GdiFlush();
        let pixels = std::slice::from_raw_parts(bits, (canvas * canvas * 4) as usize).to_vec();
        SelectObject(dc, old_font);
        SelectObject(dc, old_bitmap);
        DeleteObject(font);
        DeleteObject(bitmap);
        DeleteDC(dc);
        pixels
    };
    // White on black: the red channel is the glyph coverage.
    let coverage_at = |x: i32, y: i32| pixels[((y * canvas + x) * 4 + 2) as usize];
    let ink: Vec<(i32, i32)> =
        (0..canvas).flat_map(|y| (0..canvas).map(move |x| (x, y))).filter(|&(x, y)| coverage_at(x, y) > 0).collect();
    let mut out = vec![0u8; (size * size) as usize];
    let (Some(left), Some(right)) = (ink.iter().map(|p| p.0).min(), ink.iter().map(|p| p.0).max()) else {
        return out;
    };
    let top = ink.iter().map(|p| p.1).min().unwrap_or(0);
    let bottom = ink.iter().map(|p| p.1).max().unwrap_or(0);
    let dx = (size - (right - left + 1)) / 2 - left;
    let dy = (size - (bottom - top + 1)) / 2 - top;
    for &(x, y) in &ink {
        let (tx, ty) = (x + dx, y + dy);
        if (0..size).contains(&tx) && (0..size).contains(&ty) {
            out[(ty * size + tx) as usize] = coverage_at(x, y);
        }
    }
    out
}

/// Builds the tray icon: white for a dark taskbar, black for a light one.
pub fn create_tray_icon(vietnamese: bool, light_taskbar: bool, size: i32) -> HICON {
    let coverage = render_letter(if vietnamese { 'V' } else { 'E' }, size);
    let shade: u8 = if light_taskbar { 0 } else { 255 };
    let (color, bits) = create_dib(size, size);
    // SAFETY: `bits` has size*size BGRA pixels; the bitmaps are released after the icon copies them.
    unsafe {
        let pixels = std::slice::from_raw_parts_mut(bits, (size * size * 4) as usize);
        for (pixel, &alpha) in pixels.chunks_exact_mut(4).zip(&coverage) {
            pixel.copy_from_slice(&[shade, shade, shade, alpha]);
        }
        // The mask is ignored for 32-bit icons with alpha, but must exist.
        let mask = CreateBitmap(size, size, 1, 1, null_mut());
        let info = ICONINFO { fIcon: 1, xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color };
        let icon = CreateIconIndirect(&info);
        DeleteObject(mask);
        DeleteObject(color);
        icon
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ink_bounds(coverage: &[u8], size: i32) -> (i32, i32, i32, i32) {
        let ink: Vec<(i32, i32)> = (0..size)
            .flat_map(|y| (0..size).map(move |x| (x, y)))
            .filter(|&(x, y)| coverage[(y * size + x) as usize] > 0)
            .collect();
        let xs = ink.iter().map(|p| p.0);
        let ys = ink.iter().map(|p| p.1);
        (xs.clone().min().unwrap(), xs.max().unwrap(), ys.clone().min().unwrap(), ys.max().unwrap())
    }

    #[test]
    fn letters_are_drawn_and_centred() {
        for size in [16, 20, 24, 32] {
            for letter in ['V', 'E'] {
                let (left, right, top, bottom) = ink_bounds(&render_letter(letter, size), size);
                let margins = [left, size - 1 - right, top, size - 1 - bottom];
                assert!((margins[0] - margins[1]).abs() <= 1, "{letter}@{size} not centred: {margins:?}");
                assert!((margins[2] - margins[3]).abs() <= 1, "{letter}@{size} not centred: {margins:?}");
                let height = (bottom - top + 1) as f32 / size as f32;
                assert!((0.7..=0.9).contains(&height), "{letter}@{size} height {height}");
            }
        }
    }

    /// Writes 8x previews on taskbar-like backgrounds to target/icon-preview for a visual check.
    #[test]
    fn write_previews() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/icon-preview");
        std::fs::create_dir_all(&dir).unwrap();
        for (name, background, shade) in [("dark", 0x20u8, 255u8), ("light", 0xEE, 0)] {
            for size in [16, 24] {
                let scale = 8;
                let side = size * scale * 2;
                let mut rows = vec![background; (side * size * scale * 3) as usize];
                for (slot, vietnamese) in [true, false].into_iter().enumerate() {
                    let coverage = render_letter(if vietnamese { 'V' } else { 'E' }, size);
                    for y in 0..size * scale {
                        for x in 0..size * scale {
                            let a = u32::from(coverage[((y / scale) * size + x / scale) as usize]);
                            let value = ((u32::from(shade) * a + u32::from(background) * (255 - a)) / 255) as u8;
                            let px = slot as i32 * size * scale + x;
                            let i = ((y * side + px) * 3) as usize;
                            rows[i..i + 3].fill(value);
                        }
                    }
                }
                write_bmp(&dir.join(format!("{name}-{size}.bmp")), side, size * scale, &rows);
            }
        }
    }

    /// 24-bit bottom-up BMP; width is a multiple of 4 here, so rows need no padding.
    fn write_bmp(path: &std::path::Path, width: i32, height: i32, rgb_top_down: &[u8]) {
        let data_len = (width * height * 3) as u32;
        let mut file = Vec::new();
        file.extend_from_slice(b"BM");
        file.extend_from_slice(&(54 + data_len).to_le_bytes());
        file.extend_from_slice(&[0; 4]);
        file.extend_from_slice(&54u32.to_le_bytes());
        file.extend_from_slice(&40u32.to_le_bytes());
        file.extend_from_slice(&width.to_le_bytes());
        file.extend_from_slice(&height.to_le_bytes());
        file.extend_from_slice(&1u16.to_le_bytes());
        file.extend_from_slice(&24u16.to_le_bytes());
        file.extend_from_slice(&[0; 24]);
        for y in (0..height).rev() {
            let start = (y * width * 3) as usize;
            file.extend_from_slice(&rgb_top_down[start..start + (width * 3) as usize]);
        }
        std::fs::write(path, file).unwrap();
    }
}
