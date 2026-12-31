//! The magnifier of the color dropper, and the ring that shows the pen size.

use crate::glass::MARGIN;
use crate::painter::{bx, Painter};
use crate::theme;
use teach_core::color::Color;
use teach_core::geom::pt;
use teach_core::image::Image;
use teach_core::text;

pub const WIDTH: f32 = 124.0;
pub const HEIGHT: f32 = 160.0;
const R: f32 = 62.0;
/// Screen pixels shown across the lens.
pub const SPAN: i32 = 13;

/// `pixels` is the `SPAN`x`SPAN` neighborhood of the pointer.
pub fn render(pixels: &Image, scale: f32) -> Image {
    let mut p = Painter::new(WIDTH, HEIGHT, scale, theme::DARK);
    let c = pt(R, R);
    let middle = SPAN / 2;
    let picked = pixels.color_at(middle, middle).unwrap_or(Color::BLACK);
    let lens = R - 9.0;
    let cell = lens * 2.0 / SPAN as f32;

    p.disc(c, R, Color::WHITE);
    p.disc(c, R - 1.5, picked);
    p.disc(c, lens + 1.5, Color::WHITE);
    p.shade(bx(0.0, 0.0, R * 2.0, R * 2.0), |q| {
        let d = q.distance(c) - lens;
        let at = |v: f32| ((v - (R - lens)) / cell).floor() as i32;
        let color = pixels.color_at(at(q.x), at(q.y)).unwrap_or(Color::BLACK);
        // The lens is curved: it catches light at the top.
        let gloss = 1.0 - ((q.x - c.x) / 40.0).hypot((q.y - c.y + 40.0) / 16.0);
        let lit = color.mix(Color::WHITE, 0.28 * gloss.max(0.0));
        Some((lit, 0.5 - d * scale))
    });
    let b = bx(c.x - cell / 2.0, c.y - cell / 2.0, cell, cell).inset(-1.5);
    p.round_border(b, 3.0, 1.5, picked.contrast());

    let hex = picked.hex();
    let w = text::measure(&hex, 12.5).x + 40.0;
    let pill = bx(R - w / 2.0, HEIGHT - 30.0, w, 28.0);
    p.round_rect(pill, 14.0, theme::DARK.tint, 0.88);
    p.round_border(pill, 14.0, 1.0, theme::DARK.faint);
    p.bead(pt(pill.x + 15.0, pill.y + 14.0), 7.0, picked);
    p.text(&hex, pill.x + 28.0, pill.y + 13.5, 12.5, theme::DARK.ink);
    p.image
}

/// Position of the center of the lens inside the picture, in units.
pub fn center() -> f32 {
    R + MARGIN
}

/// A mouse pointer showing the exact size of the pen. The hot spot is the
/// middle of the picture. Readable on any background.
pub fn pen_cursor(diameter: f32, color: Option<Color>) -> Image {
    let r = (diameter / 2.0).max(2.5);
    let w = (r + 4.0).max(9.0) * 2.0;
    let mut p = Painter::new(w - 2.0 * MARGIN, w - 2.0 * MARGIN, 1.0, theme::DARK);
    let c = pt(w / 2.0 - MARGIN, w / 2.0 - MARGIN);
    p.ring(c, r + 2.0, 1.4, Color::BLACK);
    p.ring(c, r + 1.0, 1.4, Color::WHITE);
    if r > 5.0 {
        p.disc(c, 2.4, Color::WHITE);
        p.disc(c, 1.6, color.unwrap_or(Color::BLACK));
    }
    p.image
}
