// Added by Gryt-chat in 2026: the window hands DWM its own taskbar thumbnail and peek bitmap.
//! DWM draws a DirectComposition window's taskbar thumbnail at the wrong aspect ratio, so the
//! window gives DWM a bitmap of its last frame instead, fitted to the box DWM asks for.

use anyhow::{Context as _, Result};
use gpui_util::ResultExt;
use windows::{
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        UI::WindowsAndMessaging::GetWindowRect,
    },
    core::BOOL,
};

/// Premultiplied BGRA pixels, top row first.
pub(crate) struct Frame {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

impl Frame {
    pub fn make_opaque(&mut self) {
        for px in self.bgra.chunks_exact_mut(4) {
            px[3] = 255;
        }
    }
}

pub(crate) fn enable(hwnd: HWND) {
    let on: BOOL = true.into();
    for attribute in [DWMWA_FORCE_ICONIC_REPRESENTATION, DWMWA_HAS_ICONIC_BITMAP] {
        unsafe {
            DwmSetWindowAttribute(
                hwnd,
                attribute,
                &on as *const _ as _,
                size_of::<BOOL>() as u32,
            )
        }
        .log_err();
    }
}

pub(crate) fn send_thumbnail(
    hwnd: HWND,
    frame: &Frame,
    max_width: u32,
    max_height: u32,
) -> Result<()> {
    let bitmap = bitmap(&fit(frame, max_width, max_height))?;
    let sent = unsafe { DwmSetIconicThumbnail(hwnd, bitmap, 0) };
    unsafe { DeleteObject(bitmap.into()).ok().log_err() };
    sent.context("DwmSetIconicThumbnail")
}

pub(crate) fn send_live_preview(hwnd: HWND, frame: &Frame) -> Result<()> {
    let mut window = RECT::default();
    let mut client = POINT::default();
    unsafe {
        GetWindowRect(hwnd, &mut window)?;
        ClientToScreen(hwnd, &mut client).ok()?;
    }
    let offset = POINT {
        x: client.x - window.left,
        y: client.y - window.top,
    };
    let bitmap = bitmap(frame)?;
    let sent = unsafe { DwmSetIconicLivePreviewBitmap(hwnd, bitmap, Some(&offset), 0) };
    unsafe { DeleteObject(bitmap.into()).ok().log_err() };
    sent.context("DwmSetIconicLivePreviewBitmap")
}

pub(crate) fn invalidate(hwnd: HWND) {
    unsafe { DwmInvalidateIconicBitmaps(hwnd) }.log_err();
}

fn fit(frame: &Frame, max_width: u32, max_height: u32) -> Frame {
    let scale = (max_width as f32 / frame.width as f32)
        .min(max_height as f32 / frame.height as f32)
        .min(1.0);
    let width = ((frame.width as f32 * scale).round() as u32).max(1);
    let height = ((frame.height as f32 * scale).round() as u32).max(1);
    let mut bgra = vec![0u8; (width * height * 4) as usize];
    for y in 0..height {
        let (y0, y1) = span(y, height, frame.height);
        for x in 0..width {
            let (x0, x1) = span(x, width, frame.width);
            let mut sum = [0u32; 4];
            for sy in y0..y1 {
                let row = (sy * frame.width) as usize * 4;
                for px in frame.bgra[row + x0 as usize * 4..row + x1 as usize * 4].chunks_exact(4) {
                    for c in 0..4 {
                        sum[c] += px[c] as u32;
                    }
                }
            }
            let count = (y1 - y0) * (x1 - x0);
            let out = ((y * width + x) * 4) as usize;
            for c in 0..4 {
                bgra[out + c] = (sum[c] / count) as u8;
            }
        }
    }
    Frame {
        width,
        height,
        bgra,
    }
}

fn span(i: u32, small: u32, big: u32) -> (u32, u32) {
    let start = i * big / small;
    (start, ((i + 1) * big / small).max(start + 1))
}

fn bitmap(frame: &Frame) -> Result<HBITMAP> {
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: frame.width as i32,
            // A negative height makes the DIB top-down, matching the frame's row order.
            biHeight: -(frame.height as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits = std::ptr::null_mut();
    let bitmap = unsafe { CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)? };
    anyhow::ensure!(!bits.is_null(), "CreateDIBSection gave no pixels");
    unsafe {
        std::ptr::copy_nonoverlapping(frame.bgra.as_ptr(), bits as *mut u8, frame.bgra.len())
    };
    Ok(bitmap)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_keeps_a_portrait_frame_portrait() {
        let frame = Frame {
            width: 600,
            height: 1300,
            bgra: vec![200; 600 * 1300 * 4],
        };
        let small = fit(&frame, 320, 240);
        assert_eq!((small.width, small.height), (111, 240));
        assert!(small.bgra.iter().all(|&b| b == 200));
    }

    #[test]
    fn fit_never_scales_up() {
        let frame = Frame {
            width: 100,
            height: 50,
            bgra: vec![9; 100 * 50 * 4],
        };
        let same = fit(&frame, 400, 400);
        assert_eq!((same.width, same.height), (100, 50));
    }
}
