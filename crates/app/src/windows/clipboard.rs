//! Puts a picture on the clipboard in the two forms apps look for: PNG, which
//! chat apps such as Teams prefer, and a plain bitmap for everything else.

use super::wide;
use std::mem::size_of;
use std::ptr::copy_nonoverlapping;
use std::time::Duration;
use teach_core::image::Image;
use windows_sys::Win32::Foundation::{GlobalFree, HWND};
use windows_sys::Win32::Graphics::Gdi::{BITMAPINFOHEADER, BI_RGB};
use windows_sys::Win32::System::DataExchange::*;
use windows_sys::Win32::System::Memory::*;
use windows_sys::Win32::System::Ole::CF_DIB;

pub fn copy(owner: HWND, image: &Image) -> bool {
    let (png, dib) = (image.to_png(), to_dib(image));
    unsafe {
        // Another app may hold the clipboard for an instant.
        let mut open = false;
        for _ in 0..10 {
            open = OpenClipboard(owner) != 0;
            if open {
                break;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        if !open {
            return false;
        }
        EmptyClipboard();
        let format = RegisterClipboardFormatW(wide("PNG").as_ptr());
        let first = put(format, &png);
        let second = put(CF_DIB as u32, &dib);
        CloseClipboard();
        first || second
    }
}

unsafe fn put(format: u32, data: &[u8]) -> bool {
    let block = GlobalAlloc(GMEM_MOVEABLE, data.len());
    if block.is_null() {
        return false;
    }
    let to = GlobalLock(block) as *mut u8;
    if to.is_null() {
        GlobalFree(block);
        return false;
    }
    copy_nonoverlapping(data.as_ptr(), to, data.len());
    GlobalUnlock(block);
    // The clipboard owns the memory only if it accepted it.
    if SetClipboardData(format, block).is_null() {
        GlobalFree(block);
        return false;
    }
    true
}

/// Header plus 24-bit rows, bottom row first, padded to four bytes.
fn to_dib(image: &Image) -> Vec<u8> {
    let stride = (image.w as usize * 3).div_ceil(4) * 4;
    let header = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: image.w,
        biHeight: image.h,
        biPlanes: 1,
        biBitCount: 24,
        biCompression: BI_RGB,
        biSizeImage: (stride * image.h as usize) as u32,
        biXPelsPerMeter: 3780,
        biYPelsPerMeter: 3780,
        biClrUsed: 0,
        biClrImportant: 0,
    };
    let mut out = Vec::with_capacity(40 + stride * image.h as usize);
    // SAFETY: the header is plain integers without padding.
    out.extend_from_slice(unsafe {
        std::slice::from_raw_parts(
            &header as *const _ as *const u8,
            size_of::<BITMAPINFOHEADER>(),
        )
    });
    for row in image.data.chunks_exact(image.w.max(1) as usize).rev() {
        let start = out.len();
        for p in row {
            out.extend_from_slice(&p.to_le_bytes()[..3]);
        }
        out.resize(start + stride, 0);
    }
    out
}
