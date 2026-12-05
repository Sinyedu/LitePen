//! The logo's pen-and-stroke emblem as a square icon image. Shared by the app (tray and window
//! icons) and build.rs (the .exe icon), so every icon is cut from the logo the same way.

use tiny_skia::{FilterQuality, IntRect, Pixmap, PixmapPaint, Transform};

/// Crop the emblem out of the logo PNG (the wordmark is unreadable at icon sizes) and scale it
/// to `size` x `size`, centered. Pixels are premultiplied, as in every tiny-skia `Pixmap`.
pub fn emblem(png: &[u8], size: u32) -> Option<Pixmap> {
    let logo = Pixmap::decode_png(png).ok()?;
    let (w, h) = (logo.width(), logo.height());
    // The emblem sits above the wordmark (which starts ~66% down); ignore faint edge speckle.
    let rows = (h as f32 * 0.65) as u32;
    let (mut x0, mut y0, mut x1, mut y1) = (w, rows, 0, 0);
    for y in 0..rows {
        for x in 0..w {
            if logo.pixel(x, y)?.alpha() > 100 {
                (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
            }
        }
    }
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let side = (x1 - x0).max(y1 - y0) as f32;
    let k = size as f32 / side;
    // Center the emblem inside the square icon.
    let off = (
        (side - (x1 - x0) as f32) / 2.0,
        (side - (y1 - y0) as f32) / 2.0,
    );
    // Cut out just the emblem first, so nothing outside it (the wordmark) can land in the square.
    let emblem = logo.clone_rect(IntRect::from_xywh(
        x0 as i32,
        y0 as i32,
        x1 - x0 + 1,
        y1 - y0 + 1,
    )?)?;
    let mut out = Pixmap::new(size, size)?;
    out.draw_pixmap(
        0,
        0,
        emblem.as_ref(),
        &PixmapPaint {
            quality: FilterQuality::Bicubic,
            ..Default::default()
        },
        Transform::from_scale(k, k).post_translate(off.0 * k, off.1 * k),
        None,
    );
    Some(out)
}
