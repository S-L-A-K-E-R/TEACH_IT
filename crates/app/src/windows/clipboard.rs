//! Puts a picture on the clipboard in the two forms apps look for: PNG, which
//! chat apps such as Teams prefer, and a plain bitmap for everything else.
//! Files go there the way the Explorer puts them.

use super::wide;
use std::mem::size_of;
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use std::ptr::copy_nonoverlapping;
use std::time::Duration;
use teach_core::image::Image;
use windows_sys::Win32::Foundation::{GlobalFree, HWND};
use windows_sys::Win32::Graphics::Gdi::{BITMAPINFOHEADER, BI_RGB};
use windows_sys::Win32::System::DataExchange::*;
use windows_sys::Win32::System::Memory::*;
use windows_sys::Win32::System::Ole::{CF_DIB, CF_HDROP};

pub fn copy(owner: HWND, image: &Image, png: &[u8]) -> bool {
    let format = unsafe { RegisterClipboardFormatW(wide("PNG").as_ptr()) };
    replace(owner, &[(format, png), (CF_DIB as u32, &to_dib(image))])
}

pub fn copy_files(owner: HWND, files: &[PathBuf]) -> bool {
    replace(owner, &[(CF_HDROP as u32, &to_drop(files))])
}

/// Puts one thing on the clipboard, in every form given.
fn replace(owner: HWND, forms: &[(u32, &[u8])]) -> bool {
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
        let mut any = false;
        for (format, data) in forms {
            any |= put(*format, data);
        }
        CloseClipboard();
        any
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

/// A list of files: a small header, then the paths, then an empty one.
fn to_drop(files: &[PathBuf]) -> Vec<u8> {
    const HEADER: u32 = 20;
    let mut out = Vec::new();
    // Where the list starts, an unused point, and "these are wide letters".
    for field in [HEADER, 0, 0, 0, 1] {
        out.extend_from_slice(&field.to_le_bytes());
    }
    for unit in files
        .iter()
        .flat_map(|f| f.as_os_str().encode_wide().chain(Some(0)))
        .chain(Some(0))
    {
        out.extend_from_slice(&unit.to_le_bytes());
    }
    out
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
