//! Per-pixel-alpha layered window presentation (UpdateLayeredWindow).
//!
//! Why not a plain transparent window: with real per-pixel alpha, pixels whose alpha is 0 let
//! mouse input through to the apps below (so the toolbar can stay clickable in click-through
//! mode while everything else passes), and browsers don't treat the overlay as an opaque window
//! covering their page (which makes Chromium stop painting videos underneath).

use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{HWND, POINT, RECT, SIZE};
use windows_sys::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, HBITMAP,
    HDC, HGDIOBJ, ReleaseDC, SelectObject,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GetWindowLongPtrW, GetWindowRect, SPI_GETWORKAREA, SetWindowLongPtrW,
    SystemParametersInfoW, ULW_ALPHA, UpdateLayeredWindow, WS_EX_LAYERED, WS_EX_TRANSPARENT,
};

pub struct Layered {
    hwnd: HWND,
    mem: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u8,
    w: u32,
    h: u32,
}

impl Layered {
    /// Turn the window behind `hwnd` into a layered window. Nothing shows until `present`.
    pub fn new(hwnd: isize) -> Self {
        let hwnd = hwnd as HWND;
        // SAFETY: hwnd is a live window owned by this process; the DC is released right away
        // after deriving a compatible memory DC from it.
        unsafe {
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | WS_EX_LAYERED as isize);
            let screen = GetDC(null_mut());
            let mem = CreateCompatibleDC(screen);
            ReleaseDC(null_mut(), screen);
            Self {
                hwnd,
                mem,
                bmp: null_mut(),
                old: null_mut(),
                bits: null_mut(),
                w: 0,
                h: 0,
            }
        }
    }

    /// Layered windows with WS_EX_TRANSPARENT pass all mouse input to windows underneath.
    /// Keep controls in a separate owned window so they remain interactive.
    pub fn set_click_through(&self, on: bool) -> Result<(), std::io::Error> {
        // SAFETY: hwnd is a live window; preserve its other extended styles.
        unsafe {
            let ex = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE) | WS_EX_LAYERED as isize;
            let ex = if on {
                ex | WS_EX_TRANSPARENT as isize
            } else {
                ex & !(WS_EX_TRANSPARENT as isize)
            };
            if SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, ex) == 0 {
                return Err(std::io::Error::last_os_error());
            }
        }
        Ok(())
    }

    /// The RGBA pixel buffer for a `w` x `h` frame, (re)allocated when the size changes.
    /// Content is undefined; callers repaint every frame. Valid until the next call.
    pub fn buffer(&mut self, w: u32, h: u32) -> Option<&mut [u8]> {
        if self.bits.is_null() || (self.w, self.h) != (w, h) {
            self.free_bitmap();
            // SAFETY: standard top-down 32bpp DIB section; the returned memory lives as long as
            // the bitmap, which we keep selected into `mem` until `free_bitmap`.
            unsafe {
                let mut info: BITMAPINFO = std::mem::zeroed();
                info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
                info.bmiHeader.biWidth = w as i32;
                info.bmiHeader.biHeight = -(h as i32);
                info.bmiHeader.biPlanes = 1;
                info.bmiHeader.biBitCount = 32;
                info.bmiHeader.biCompression = BI_RGB;
                let mut bits = null_mut();
                let bmp =
                    CreateDIBSection(self.mem, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
                if bmp.is_null() || bits.is_null() {
                    return None;
                }
                self.old = SelectObject(self.mem, bmp);
                self.bmp = bmp;
                self.bits = bits.cast();
                (self.w, self.h) = (w, h);
            }
        }
        // SAFETY: `bits` points to w*h*4 bytes owned by the DIB section; &mut self guarantees
        // exclusive access.
        Some(unsafe { std::slice::from_raw_parts_mut(self.bits, w as usize * h as usize * 4) })
    }

    /// Show the buffer. It must hold premultiplied RGBA; this converts it to BGRA in place.
    pub fn present(&mut self) {
        if self.bits.is_null() {
            return;
        }
        // SAFETY: same buffer as in `buffer`.
        let px = unsafe {
            std::slice::from_raw_parts_mut(self.bits, self.w as usize * self.h as usize * 4)
        };
        for p in px.as_chunks_mut::<4>().0 {
            p.swap(0, 2);
        }
        let src = POINT { x: 0, y: 0 };
        // Windows requires a size whenever a source bitmap is given (a null size is rejected and the
        // window just stays blank). Use the window's own current size so the call can never resize
        // it; sizing it from our bitmap once shrank the window on every redraw.
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        // SAFETY: writes a RECT through a pointer to a local.
        unsafe { GetWindowRect(self.hwnd, &mut rect) };
        let size = SIZE {
            cx: rect.right - rect.left,
            cy: rect.bottom - rect.top,
        };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        // SAFETY: all pointers refer to locals that outlive the call. A null position keeps the
        // window where it is, and `size` is its current size, so nothing moves or resizes.
        unsafe {
            UpdateLayeredWindow(
                self.hwnd,
                null_mut(),
                null(),
                &size,
                self.mem,
                &src,
                0,
                &blend,
                ULW_ALPHA,
            );
        }
    }

    fn free_bitmap(&mut self) {
        if !self.bmp.is_null() {
            // SAFETY: restores the DC's original bitmap, then deletes ours.
            unsafe {
                SelectObject(self.mem, self.old);
                DeleteObject(self.bmp);
            }
            self.bmp = null_mut();
            self.bits = null_mut();
        }
    }
}

impl Drop for Layered {
    fn drop(&mut self) {
        self.free_bitmap();
        // SAFETY: `mem` was created by CreateCompatibleDC and is no longer used.
        unsafe {
            DeleteDC(self.mem);
        }
    }
}

/// The primary monitor's work area (the screen minus the taskbar) as (x, y, width, height).
pub fn work_area() -> Option<(i32, i32, u32, u32)> {
    let mut r = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: SPI_GETWORKAREA writes a RECT through the pointer, which refers to a local.
    let ok = unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut r as *mut RECT).cast(), 0) };
    (ok != 0 && r.right > r.left && r.bottom > r.top).then(|| {
        (
            r.left,
            r.top,
            (r.right - r.left) as u32,
            (r.bottom - r.top) as u32,
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, WS_EX_TOOLWINDOW, WS_POPUP,
    };

    #[test]
    fn click_through_switch_preserves_layered_and_tool_window_styles() {
        let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
        // SAFETY: STATIC is a system class; the hidden test window owns no borrowed data.
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW,
                class.as_ptr(),
                null(),
                WS_POPUP,
                0,
                0,
                16,
                16,
                null_mut(),
                null_mut(),
                null_mut(),
                null(),
            )
        };
        assert!(!hwnd.is_null(), "{}", std::io::Error::last_os_error());
        let layered = Layered::new(hwnd as isize);
        for on in [true, false, true, false] {
            layered.set_click_through(on).unwrap();
            // SAFETY: hwnd remains live until the end of this test.
            let ex = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) } as u32;
            assert_ne!(ex & WS_EX_LAYERED, 0);
            assert_ne!(ex & WS_EX_TOOLWINDOW, 0);
            assert_eq!(ex & WS_EX_TRANSPARENT != 0, on);
        }
        drop(layered);
        // SAFETY: this test created the window and has released the presenter.
        unsafe { DestroyWindow(hwnd) };
    }
}
