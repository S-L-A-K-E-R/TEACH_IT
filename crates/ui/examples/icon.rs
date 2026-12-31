//! Draws the app icon: `cargo run -p teach-ui --example icon -- icon.ico`.

use teach_core::brush::{BrushKind, Nib};
use teach_core::color::{rgb, Color};
use teach_core::geom::pt;
use teach_core::image::Image;
use teach_core::raster::Paint;
use teach_core::smoothing::InkPoint;
use teach_ui::glass::MARGIN;
use teach_ui::painter::{bx, Painter};
use teach_ui::theme;

fn main() {
    let path = std::env::args().nth(1).unwrap_or("icon.ico".into());
    let pictures: Vec<(i32, Vec<u8>)> = [16, 24, 32, 48, 64, 256]
        .map(|size| (size, draw(size).to_png_with_alpha()))
        .to_vec();
    let mut ico = vec![0, 0, 1, 0, pictures.len() as u8, 0];
    let mut offset = 6 + 16 * pictures.len() as u32;
    for (size, png) in &pictures {
        ico.extend([*size as u8, *size as u8, 0, 0, 1, 0, 32, 0]);
        ico.extend((png.len() as u32).to_le_bytes());
        ico.extend(offset.to_le_bytes());
        offset += png.len() as u32;
    }
    for (_, png) in pictures {
        ico.extend(png);
    }
    std::fs::write(path, ico).expect("writable path");
}

/// A stroke of light on a glass tile.
fn draw(size: i32) -> Image {
    // The painter works in units with a margin; an icon has none.
    let scale = size as f32 / 128.0;
    let w = 128.0 - 2.0 * MARGIN;
    let mut p = Painter::new(w, w, scale, theme::DARK);
    let tile = bx(-MARGIN + 4.0, -MARGIN + 4.0, 120.0, 120.0);
    p.round_rect(tile, 30.0, rgb(24, 28, 52), 1.0);
    p.gel(tile, 30.0);
    p.round_rect(tile.inset(6.0), 25.0, rgb(18, 22, 44), 0.55);
    let wave: Vec<InkPoint> = (0..=60)
        .map(|i| {
            let t = i as f32 / 60.0;
            InkPoint {
                p: pt(
                    -MARGIN + 26.0 + t * 76.0,
                    50.0 - (t * std::f32::consts::TAU).sin() * 26.0,
                ),
                r: 7.0,
            }
        })
        .collect();
    let paint = Paint::pen(Color::WHITE, &BrushKind::Neon.spec());
    p.ink(&wave, Nib::Round, &paint);
    p.image
}
