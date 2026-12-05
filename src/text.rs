//! Minimal text rendering for tooltips. The font is loaded lazily from Windows' own fonts so
//! nothing is embedded and nothing is paid for until the first tooltip appears.

use fontdue::{Font, FontSettings};
use tiny_skia::PixmapMut;

pub fn load() -> Option<Font> {
    let bytes = std::fs::read(r"C:\Windows\Fonts\segoeui.ttf").ok()?;
    Font::from_bytes(bytes, FontSettings::default()).ok()
}

pub fn measure(font: &Font, text: &str, px: f32) -> f32 {
    text.chars()
        .map(|c| font.metrics(c, px).advance_width)
        .sum()
}

/// (ascent, descent) in pixels; descent is negative.
pub fn vertical(font: &Font, px: f32) -> (f32, f32) {
    font.horizontal_line_metrics(px)
        .map_or((px, -px * 0.25), |m| (m.ascent, m.descent))
}

/// Draw `text` with its baseline at `baseline`, blending onto the premultiplied pixmap.
pub fn draw(
    pm: &mut PixmapMut,
    font: &Font,
    text: &str,
    x: f32,
    baseline: f32,
    px: f32,
    rgb: (u8, u8, u8),
) {
    let (w, h) = (pm.width() as i32, pm.height() as i32);
    let data = pm.data_mut();
    let mut pen = x;
    for c in text.chars() {
        let (m, coverage) = font.rasterize(c, px);
        let gx = (pen + m.xmin as f32).round() as i32;
        let gy = (baseline - m.ymin as f32 - m.height as f32).round() as i32;
        for row in 0..m.height {
            for col in 0..m.width {
                let a = coverage[row * m.width + col] as u32;
                let (px_x, px_y) = (gx + col as i32, gy + row as i32);
                if a == 0 || px_x < 0 || px_y < 0 || px_x >= w || px_y >= h {
                    continue;
                }
                let i = (px_y * w + px_x) as usize * 4;
                let inv = 255 - a;
                for (k, c) in [rgb.0, rgb.1, rgb.2].into_iter().enumerate() {
                    data[i + k] = ((c as u32 * a + data[i + k] as u32 * inv) / 255) as u8;
                }
                data[i + 3] = (a + data[i + 3] as u32 * inv / 255) as u8;
            }
        }
        pen += m.advance_width;
    }
}
