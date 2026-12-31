//! Teach It on Windows, on the bare Win32 API: no framework, no web page, no
//! graphics card. Windows are "layered": we hand the system finished pixels
//! with transparency and it blends them over the desktop.

mod app;
mod clipboard;
pub mod events;
mod files;
mod layered;
pub mod screen;

pub use app::run;

/// Text for the system: UTF-16 with a final zero.
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
