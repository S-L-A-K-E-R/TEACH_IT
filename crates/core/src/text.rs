//! Typed text, drawn with a font already installed on the computer.

use crate::geom::{pt, Point};
use crate::raster::Mask;
use ab_glyph::{Font, FontVec, PxScale, ScaleFont};
use std::sync::OnceLock;

const FONT_FILES: &[&str] = &[
    "C:\\Windows\\Fonts\\segoeui.ttf",
    "C:\\Windows\\Fonts\\arial.ttf",
    "/System/Library/Fonts/Supplemental/Arial.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
];

fn font() -> Option<&'static FontVec> {
    static FONT: OnceLock<Option<FontVec>> = OnceLock::new();
    FONT.get_or_init(|| {
        FONT_FILES
            .iter()
            .filter_map(|path| std::fs::read(path).ok())
            .find_map(|data| FontVec::try_from_vec(data).ok())
    })
    .as_ref()
}

pub fn line_height(size: f32) -> f32 {
    size * 1.3
}

/// Width and height of a block of text.
pub fn measure(text: &str, size: f32) -> Point {
    let lines = text.split('\n');
    let mut width: f32 = 0.0;
    let mut count = 0;
    for line in lines {
        width = width.max(layout(line, size, |_, _| {}));
        count += 1;
    }
    pt(width, count as f32 * line_height(size))
}

/// Position of the caret after the last character, relative to the top left.
pub fn caret(text: &str, size: f32) -> Point {
    let last = text.rsplit('\n').next().unwrap_or("");
    pt(
        layout(last, size, |_, _| {}),
        text.matches('\n').count() as f32 * line_height(size),
    )
}

/// Stamps text whose top left corner is at `origin`.
pub fn draw(mask: &mut Mask, text: &str, size: f32, origin: Point) {
    let Some(font) = font() else { return };
    let scaled = font.as_scaled(px_scale(font, size));
    let leading = (line_height(size) - scaled.height()) / 2.0;
    for (i, line) in text.split('\n').enumerate() {
        let baseline = origin.y + i as f32 * line_height(size) + leading + scaled.ascent();
        layout(line, size, |id, x| {
            let glyph =
                id.with_scale_and_position(scaled.scale(), ab_glyph::point(origin.x + x, baseline));
            if let Some(outline) = font.outline_glyph(glyph) {
                let b = outline.px_bounds();
                let (x0, y0) = (b.min.x as i32, b.min.y as i32);
                outline.draw(|x, y, c| mask.plot(x0 + x as i32, y0 + y as i32, c));
            }
        });
    }
}

fn px_scale(font: &FontVec, size: f32) -> PxScale {
    // `size` is the em size, as in every word processor.
    let units = font.units_per_em().unwrap_or(1000.0);
    PxScale::from(size * font.height_unscaled() / units)
}

fn layout(line: &str, size: f32, mut place: impl FnMut(ab_glyph::GlyphId, f32)) -> f32 {
    let Some(font) = font() else { return 0.0 };
    let scaled = font.as_scaled(px_scale(font, size));
    let mut x = 0.0;
    let mut previous = None;
    for ch in line.chars().filter(|c| !c.is_control()) {
        let id = font.glyph_id(ch);
        if let Some(prev) = previous {
            x += scaled.kern(prev, id);
        }
        place(id, x);
        x += scaled.h_advance(id);
        previous = Some(id);
    }
    x
}
