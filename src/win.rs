use std::ffi::c_void;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{BOOL, HWND};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMWCP_ROUND,
};
use windows::Win32::Graphics::GdiPlus::*;
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, HICON};

pub struct GdiplusGuard {
    token: usize,
}

impl GdiplusGuard {
    pub fn new() -> Option<Self> {
        unsafe {
            let input = GdiplusStartupInput {
                GdiplusVersion: 1,
                DebugEventCallback: 0,
                SuppressBackgroundThread: BOOL(0),
                SuppressExternalCodecs: BOOL(0),
            };
            let mut token = 0usize;
            let status = GdiplusStartup(&mut token, &input, std::ptr::null_mut());
            if status == Ok {
                Some(Self { token })
            } else {
                None
            }
        }
    }
}

impl Drop for GdiplusGuard {
    fn drop(&mut self) {
        unsafe {
            GdiplusShutdown(self.token);
        }
    }
}

pub fn hicon_to_rgba(hicon: HICON) -> Option<(Vec<u8>, u32, u32)> {
    unsafe {
        let mut bmp: *mut GpBitmap = std::ptr::null_mut();
        let status = GdipCreateBitmapFromHICON(hicon, &mut bmp);
        if status != Ok || bmp.is_null() {
            return None;
        }
        let mut w = 0u32;
        let mut h = 0u32;
        let _ = GdipGetImageWidth(bmp as *mut GpImage, &mut w);
        let _ = GdipGetImageHeight(bmp as *mut GpImage, &mut h);
        if w == 0 || h == 0 {
            let _ = GdipDisposeImage(bmp as *mut GpImage);
            return None;
        }
        let rect = Rect { X: 0, Y: 0, Width: w as i32, Height: h as i32 };
        let mut data = BitmapData::default();
        let status = GdipBitmapLockBits(
            bmp,
            &rect,
            ImageLockModeRead.0 as u32,
            0x0026200A,
            &mut data,
        );
        if status != Ok || data.Scan0.is_null() {
            let _ = GdipDisposeImage(bmp as *mut GpImage);
            return None;
        }
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        let stride = data.Stride as isize;
        let base = data.Scan0 as *const u8;
        let mut any_alpha = false;
        for y in 0..h as isize {
            let row = base.offset(y * stride);
            for x in 0..w as usize {
                let p = row.add(x * 4);
                let b = *p;
                let g = *p.add(1);
                let r = *p.add(2);
                let a = *p.add(3);
                if a != 0 {
                    any_alpha = true;
                }
                let o = (y as usize * w as usize + x) * 4;
                rgba[o] = r;
                rgba[o + 1] = g;
                rgba[o + 2] = b;
                rgba[o + 3] = a;
            }
        }
        let _ = GdipBitmapUnlockBits(bmp, &mut data);
        let _ = GdipDisposeImage(bmp as *mut GpImage);
        if !any_alpha {
            for px in rgba.chunks_exact_mut(4) {
                px[3] = 255;
            }
        }
        Some((rgba, w, h))
    }
}

pub fn apply_dwm(hwnd: HWND, dark: bool) {
    if hwnd.0.is_null() {
        return;
    }
    unsafe {
        let corner = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner as *const _ as *const c_void,
            std::mem::size_of_val(&corner) as u32,
        );
        let d: i32 = if dark { 1 } else { 0 };
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &d as *const i32 as *const c_void,
            std::mem::size_of::<i32>() as u32,
        );
    }
}

pub fn find_window(title: &str) -> HWND {
    let w: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe { FindWindowW(PCWSTR::null(), PCWSTR(w.as_ptr())).unwrap_or_default() }
}
