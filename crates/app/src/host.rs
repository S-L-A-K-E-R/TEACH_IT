//! What the app needs from an operating system.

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

    fn copy_picture(&mut self, image: &Image) -> bool;
    /// Saves to the pictures folder and returns a readable location.
    fn save_picture(&mut self, image: &Image) -> Option<String>;
    /// Gives the keyboard back to the app used before and pastes there.
    fn paste_into_previous_app(&mut self);

    fn toast(&mut self, message: &str);

    /// Small private files: settings and boards.
    fn load(&mut self, name: &str) -> Option<Vec<u8>>;
    fn store(&mut self, name: &str, data: &[u8]);

    fn quit(&mut self);
}
