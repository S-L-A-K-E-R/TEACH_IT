//! What the app needs from an operating system.

use crate::class::Clock;
use std::io;
use std::path::{Path, PathBuf};
use teach_core::color::Color;
use teach_core::image::Image;

/// The screen being drawn on.
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub w: i32,
    pub h: i32,
    /// Stays the same for a given screen while the app runs.
    pub key: String,
    /// 1.0 at 96 dots per inch.
    pub scale: f32,
}

/// Slow work done away from the interface, and the files it made.
pub type Job = Box<dyn FnOnce() -> io::Result<Vec<PathBuf>> + Send>;

pub trait Host {
    /// The screen the user chose to work on.
    fn target(&mut self) -> Target;

    /// Takes a picture of the target screen, drawings included, toolbar
    /// excluded.
    fn capture(&mut self) -> Option<Image>;

    /// Shows the drawing layer over the target screen. When `interactive` is
    /// false, the mouse goes through it to the other apps.
    fn show_canvas(&mut self, interactive: bool);
    fn hide_canvas(&mut self);

    /// Lets the user pick any color of any screen; the answer comes later
    /// through [`Session::picked`](crate::session::Session::picked).
    fn start_picking(&mut self);
    /// The color at a pixel of the target screen.
    fn color_at(&mut self, x: i32, y: i32) -> Option<Color>;

    /// Puts a picture on the clipboard. `png` is the same picture as a file.
    fn copy_picture(&mut self, image: &Image, png: &[u8]) -> bool;
    /// Puts files on the clipboard, to be attached where they are pasted.
    fn copy_files(&mut self, files: &[PathBuf]) -> bool;
    fn open_folder(&mut self, folder: &Path);
    /// Where the pictures of all classes go.
    fn pictures_folder(&mut self) -> Option<PathBuf>;
    fn clock(&mut self) -> Clock;
    /// Runs in the background; the answer comes later through
    /// [`Session::exported`](crate::session::Session::exported).
    fn run(&mut self, job: Job);
    /// Gives the keyboard back to the app used before and pastes there.
    fn paste_into_previous_app(&mut self);

    fn toast(&mut self, message: &str);

    /// Small private files: settings and boards.
    fn load(&mut self, name: &str) -> Option<Vec<u8>>;
    fn store(&mut self, name: &str, data: &[u8]);

    fn quit(&mut self);
}
