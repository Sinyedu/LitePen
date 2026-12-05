//! Screen snapshot via GDI: grabs what is currently on screen (including our overlay's pixels).

use std::path::PathBuf;

use tiny_skia::{IntSize, Pixmap};
use windows_sys::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits,
    ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CAPTUREBLT, DIB_RGB_COLORS,
    SRCCOPY,
};

/// Copy the screen rectangle at (x, y) of size w x h into an opaque pixmap.
pub fn screen_rect(x: i32, y: i32, w: u32, h: u32) -> Option<Pixmap> {
    let size = IntSize::from_wh(w, h)?;
    let mut buf = vec![0u8; w as usize * h as usize * 4];
    // SAFETY: plain GDI calls; every handle acquired below is released before returning, and
    // `buf` is exactly w*h*4 bytes, matching the 32bpp top-down DIB requested.
    let copied = unsafe {
        let screen = GetDC(std::ptr::null_mut());
        if screen.is_null() {
            return None;
        }
        let mem = CreateCompatibleDC(screen);
        let bmp = CreateCompatibleBitmap(screen, w as i32, h as i32);
        let old = SelectObject(mem, bmp);
        let mut ok = BitBlt(mem, 0, 0, w as i32, h as i32, screen, x, y, SRCCOPY | CAPTUREBLT) != 0;
        if ok {
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = w as i32;
            info.bmiHeader.biHeight = -(h as i32); // top-down
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            info.bmiHeader.biCompression = BI_RGB;
            ok = GetDIBits(mem, bmp, 0, h, buf.as_mut_ptr().cast(), &mut info, DIB_RGB_COLORS) != 0;
        }
        SelectObject(mem, old);
        DeleteObject(bmp);
        DeleteDC(mem);
        ReleaseDC(std::ptr::null_mut(), screen);
        ok
    };
    if !copied {
        return None;
    }
    for px in buf.chunks_exact_mut(4) {
        px.swap(0, 2); // BGRA -> RGBA
        px[3] = 255;
    }
    Pixmap::from_vec(buf, size)
}

/// Capture the rectangle and save it as a PNG in Pictures\Litepen. Returns the file path.
pub fn save_snapshot(x: i32, y: i32, w: u32, h: u32) -> Result<PathBuf, String> {
    let pm = screen_rect(x, y, w, h).ok_or("screen capture failed")?;
    let home = std::env::var_os("USERPROFILE").ok_or("USERPROFILE is not set")?;
    let dir = PathBuf::from(home).join("Pictures").join("Litepen");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let path = dir.join(format!("litepen-{secs}.png"));
    pm.save_png(&path).map_err(|e| e.to_string())?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    #[test]
    fn captures_requested_size() {
        let pm = super::screen_rect(0, 0, 200, 100).expect("needs an interactive desktop session");
        assert_eq!((pm.width(), pm.height()), (200, 100));
        assert!(pm.data().iter().any(|&b| b != 0), "capture is all black");
    }
}
