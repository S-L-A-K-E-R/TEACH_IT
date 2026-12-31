//! A borderless window made of pixels with transparency.

use super::events::Role;
use super::screen::Dib;
use super::wide;
use crate::brand;
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use teach_core::geom::IRect;
use teach_core::image::Image;
use windows_sys::Win32::Foundation::{HWND, POINT, RECT, SIZE};
use windows_sys::Win32::Graphics::Gdi::{
    GetDC, ReleaseDC, AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub struct Layered {
    pub hwnd: HWND,
    dib: Option<Dib>,
    pub x: i32,
    pub y: i32,
    visible: bool,
}

impl Layered {
    /// `owner` stays below this window. Windows never take the focus by
    /// themselves, so Teams keeps the keyboard while the toolbar is used.
    pub fn new(role: Role, owner: HWND) -> Layered {
        let class = wide(super::events::CLASS);
        let title = wide(brand::NAME);
        let mut ex = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW;
        if role != Role::Canvas && role != Role::Picker {
            ex |= WS_EX_NOACTIVATE;
        }
        if matches!(role, Role::Tip | Role::Toast | Role::Loupe) {
            ex |= WS_EX_TRANSPARENT;
        }
        let hwnd = unsafe {
            let hwnd = CreateWindowExW(
                ex,
                class.as_ptr(),
                title.as_ptr(),
                WS_POPUP,
                0,
                0,
                1,
                1,
                owner,
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, role as isize);
            hwnd
        };
        Layered {
            hwnd,
            dib: None,
            x: 0,
            y: 0,
            visible: false,
        }
    }

    pub fn is_visible(&self) -> bool {
        self.visible
    }

    /// Makes room for `w`x`h` pixels. Returns false if memory ran out.
    pub fn resize(&mut self, w: i32, h: i32) -> bool {
        if !self.dib.as_ref().is_some_and(|d| d.w == w && d.h == h) {
            self.dib = None;
            unsafe {
                let dc = GetDC(null_mut());
                self.dib = Dib::new(dc, w, h);
                ReleaseDC(null_mut(), dc);
            }
        }
        self.dib.is_some()
    }

    pub fn pixels(&mut self) -> &mut [u32] {
        match &mut self.dib {
            Some(d) => d.pixels_mut(),
            None => &mut [],
        }
    }

    pub fn move_to(&mut self, x: i32, y: i32) {
        (self.x, self.y) = (x, y);
    }

    /// Hands the pixels in `dirty` to the system, at the current position.
    pub fn present(&self, dirty: IRect) {
        let Some(dib) = &self.dib else { return };
        let at = POINT {
            x: self.x,
            y: self.y,
        };
        let size = SIZE {
            cx: dib.w,
            cy: dib.h,
        };
        let from = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let rect = RECT {
            left: dirty.x0,
            top: dirty.y0,
            right: dirty.x1,
            bottom: dirty.y1,
        };
        unsafe {
            let info = UPDATELAYEREDWINDOWINFO {
                cbSize: size_of::<UPDATELAYEREDWINDOWINFO>() as u32,
                pptDst: &at,
                psize: &size,
                hdcSrc: dib.dc,
                pptSrc: &from,
                pblend: &blend,
                dwFlags: ULW_ALPHA,
                prcDirty: &rect,
                ..zeroed()
            };
            UpdateLayeredWindowIndirect(self.hwnd, &info);
        }
    }

    /// Replaces the whole content.
    pub fn show_image(&mut self, image: &Image) {
        if self.resize(image.w, image.h) {
            self.pixels().copy_from_slice(&image.data);
            self.present(IRect::of_size(image.w, image.h));
            self.show();
        }
    }

    pub fn show(&mut self) {
        if !self.visible {
            self.visible = true;
            unsafe {
                ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            }
            self.raise();
        }
    }

    pub fn raise(&self) {
        unsafe {
            SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }

    /// Hides the window and gives its memory back.
    pub fn hide(&mut self) {
        if self.visible {
            self.visible = false;
            unsafe {
                ShowWindow(self.hwnd, SW_HIDE);
            }
            self.dib = None;
        }
    }

    /// Lets the mouse through to whatever is below.
    pub fn set_click_through(&self, through: bool) {
        unsafe {
            let ex = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE) as u32;
            let new = if through {
                ex | WS_EX_TRANSPARENT
            } else {
                ex & !WS_EX_TRANSPARENT
            };
            if new != ex {
                SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, new as isize);
            }
        }
    }

    /// Leaves the window out of screen sharing and pictures. Returns false on
    /// systems that cannot do it (before Windows 10 version 2004).
    pub fn exclude_from_capture(&self, exclude: bool) -> bool {
        let affinity = if exclude {
            WDA_EXCLUDEFROMCAPTURE
        } else {
            WDA_NONE
        };
        unsafe { SetWindowDisplayAffinity(self.hwnd, affinity) != 0 }
    }
}
