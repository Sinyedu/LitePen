//! Screen snapshot via GDI: grabs what is currently on screen (including our overlay's pixels).

use std::{
    fs::OpenOptions,
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
};

use tiny_skia::{IntSize, Pixmap};
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CAPTUREBLT, CreateCompatibleBitmap,
    CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, ReleaseDC,
    SRCCOPY, SelectObject,
};

/// Copy the screen rectangle at (x, y) of size w x h into an opaque pixmap.
pub fn screen_rect(x: i32, y: i32, w: u32, h: u32) -> Option<Pixmap> {
    let size = IntSize::from_wh(w, h)?;
    let len = (w as usize).checked_mul(h as usize)?.checked_mul(4)?;
    let mut buf = vec![0u8; len];
    // SAFETY: every acquired handle is released on all paths. The buffer matches the
    // requested 32bpp top-down DIB, and the bitmap is deselected before GetDIBits.
    let copied = unsafe {
        let screen = GetDC(std::ptr::null_mut());
        if screen.is_null() {
            return None;
        }
        let mem = CreateCompatibleDC(screen);
        if mem.is_null() {
            ReleaseDC(std::ptr::null_mut(), screen);
            return None;
        }
        let bmp = CreateCompatibleBitmap(screen, w as i32, h as i32);
        if bmp.is_null() {
            DeleteDC(mem);
            ReleaseDC(std::ptr::null_mut(), screen);
            return None;
        }
        let old = SelectObject(mem, bmp);
        let selected = !old.is_null() && old as isize != -1;
        let mut ok = selected
            && BitBlt(
                mem,
                0,
                0,
                w as i32,
                h as i32,
                screen,
                x,
                y,
                SRCCOPY | CAPTUREBLT,
            ) != 0;
        if selected {
            let restored = SelectObject(mem, old);
            ok &= !restored.is_null() && restored as isize != -1;
        }
        if ok {
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = w as i32;
            info.bmiHeader.biHeight = -(h as i32); // top-down
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            info.bmiHeader.biCompression = BI_RGB;
            ok = GetDIBits(
                mem,
                bmp,
                0,
                h,
                buf.as_mut_ptr().cast(),
                &mut info,
                DIB_RGB_COLORS,
            ) == h as i32;
        }
        // Destroy the DC first, so even a failed restore cannot leave the bitmap selected.
        DeleteDC(mem);
        DeleteObject(bmp);
        ReleaseDC(std::ptr::null_mut(), screen);
        ok
    };
    if !copied {
        return None;
    }
    for px in buf.as_chunks_mut::<4>().0 {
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
    save_png(&pm, &dir, secs)
}

/// Reserve the filename atomically, including when multiple instances capture at once.
fn save_png(pm: &Pixmap, dir: &Path, secs: u64) -> Result<PathBuf, String> {
    let data = pm.encode_png().map_err(|e| e.to_string())?;
    for suffix in 0..=u64::MAX {
        let name = if suffix == 0 {
            format!("litepen-{secs}.png")
        } else {
            format!("litepen-{secs}-{suffix}.png")
        };
        let path = dir.join(name);
        let mut file = match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => file,
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        };
        let result = file.write_all(&data);
        drop(file);
        if let Err(e) = result {
            let _ = std::fs::remove_file(&path);
            return Err(e.to_string());
        }
        return Ok(path);
    }
    Err("no unused snapshot filename available".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn captures_requested_size() {
        let pm = screen_rect(0, 0, 200, 100).expect("needs an interactive desktop session");
        assert_eq!((pm.width(), pm.height()), (200, 100));
        assert!(pm.data().iter().any(|&b| b != 0), "capture is all black");
    }

    #[test]
    fn concurrent_snapshots_preserve_existing_files() {
        let dir = std::env::temp_dir().join(format!(
            "litepen-snapshot-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&dir).unwrap();
        let original = dir.join("litepen-123.png");
        std::fs::write(&original, b"existing snapshot").unwrap();
        let paths = std::thread::scope(|scope| {
            let handles: Vec<_> = (0..4)
                .map(|_| {
                    let dir = &dir;
                    scope.spawn(move || save_png(&Pixmap::new(2, 2).unwrap(), dir, 123).unwrap())
                })
                .collect();
            handles
                .into_iter()
                .map(|h| h.join().unwrap())
                .collect::<Vec<_>>()
        });
        assert_eq!(std::fs::read(original).unwrap(), b"existing snapshot");
        let unique: std::collections::HashSet<_> = paths.iter().collect();
        assert_eq!(unique.len(), 4);
        for path in paths {
            let png = Pixmap::load_png(path).unwrap();
            assert_eq!((png.width(), png.height()), (2, 2));
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
