//! Monitors and pictures of what they show.

use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use teach_core::color::Color;
use teach_core::geom::IRect;
use teach_core::image::Image;
use windows_sys::Win32::Foundation::{LPARAM, RECT};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::WindowsAndMessaging::MONITORINFOF_PRIMARY;

#[derive(Clone, Debug)]
pub struct Monitor {
    pub area: IRect,
    /// Without the taskbar.
    pub work: IRect,
    pub scale: f32,
    pub name: String,
    primary: bool,
}

fn irect(r: &RECT) -> IRect {
    IRect::new(r.left, r.top, r.right, r.bottom)
}

/// The main screen first, then the others from left to right.
pub fn monitors() -> Vec<Monitor> {
    unsafe extern "system" fn each(
        monitor: HMONITOR,
        _: HDC,
        _: *mut RECT,
        list: LPARAM,
    ) -> windows_sys::core::BOOL {
        let list = &mut *(list as *mut Vec<Monitor>);
        let mut info: MONITORINFOEXW = zeroed();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(monitor, &mut info.monitorInfo) != 0 {
            let (mut dx, mut dy) = (96, 96);
            GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
            let end = info.szDevice.iter().position(|c| *c == 0).unwrap_or(32);
            list.push(Monitor {
                area: irect(&info.monitorInfo.rcMonitor),
                work: irect(&info.monitorInfo.rcWork),
                scale: dx.max(96) as f32 / 96.0,
                name: String::from_utf16_lossy(&info.szDevice[..end]),
                primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
            });
        }
        1
    }
    let mut list: Vec<Monitor> = Vec::new();
    unsafe {
        EnumDisplayMonitors(
            null_mut(),
            null(),
            Some(each),
            &mut list as *mut _ as LPARAM,
        );
    }
    list.sort_by_key(|m| (!m.primary, m.area.x0, m.area.y0));
    list
}

/// Copies a part of the desktop. Windows excluded from capture are skipped by
/// the system and show what is behind them.
pub fn capture(area: IRect) -> Option<Image> {
    if area.is_empty() {
        return None;
    }
    unsafe {
        let screen = GetDC(null_mut());
        if screen.is_null() {
            return None;
        }
        let picture = Dib::new(screen, area.width(), area.height()).and_then(|dib| {
            let done = BitBlt(
                dib.dc,
                0,
                0,
                area.width(),
                area.height(),
                screen,
                area.x0,
                area.y0,
                SRCCOPY,
            );
            GdiFlush();
            (done != 0).then(|| Image {
                w: area.width(),
                h: area.height(),
                data: dib.pixels().iter().map(|p| p | 0xFF00_0000).collect(),
            })
        });
        ReleaseDC(null_mut(), screen);
        picture
    }
}

pub fn color_at(x: i32, y: i32) -> Option<Color> {
    capture(IRect::new(x, y, x + 1, y + 1)).and_then(|i| i.color_at(0, 0))
}

/// A bitmap whose pixels we and the system can both touch, top row first.
pub(super) struct Dib {
    pub dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u32,
    pub w: i32,
    pub h: i32,
}

impl Dib {
    pub fn new(like: HDC, w: i32, h: i32) -> Option<Dib> {
        unsafe {
            let dc = CreateCompatibleDC(like);
            let mut info: BITMAPINFO = zeroed();
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..zeroed()
            };
            let mut bits = null_mut();
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bitmap.is_null() || bits.is_null() {
                DeleteDC(dc);
                return None;
            }
            let old = SelectObject(dc, bitmap);
            Some(Dib {
                dc,
                bitmap,
                old,
                bits: bits as *mut u32,
                w,
                h,
            })
        }
    }

    pub fn pixels(&self) -> &[u32] {
        // SAFETY: the section holds w * h 32-bit pixels for as long as `self`.
        unsafe { std::slice::from_raw_parts(self.bits, (self.w * self.h) as usize) }
    }

    pub fn pixels_mut(&mut self) -> &mut [u32] {
        // SAFETY: as above, and `&mut self` makes the access unique.
        unsafe { std::slice::from_raw_parts_mut(self.bits, (self.w * self.h) as usize) }
    }
}

impl Drop for Dib {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}
