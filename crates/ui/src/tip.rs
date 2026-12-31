//! Button hints and short messages.

use crate::glass::Glass;
use crate::painter::Painter;
use crate::theme::Theme;
use teach_core::image::Image;
use teach_core::text;

pub fn render(message: &str, scale: f32, large: bool, theme: Theme) -> Image {
    let (size, pad, h) = if large {
        (15.0, 20.0, 42.0)
    } else {
        (12.5, 11.0, 28.0)
    };
    let w = text::measure(message, size).x + pad * 2.0;
    let mut p = Painter::new(w, h, scale, theme);
    p.text(message, pad, h / 2.0 - 0.5, size, theme.ink);
    p.image
}

pub fn glass() -> Glass {
    Glass {
        radius: 14.0,
        tint: 0.62,
        light: None,
    }
}
