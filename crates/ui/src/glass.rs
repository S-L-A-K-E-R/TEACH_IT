//! Liquid glass.
//!
//! The glass is computed from a picture of what is behind it: softened in the
//! middle, bent like a lens near the rim, tinted for legibility, then lit
//! along the edge. The picture is only as big as the toolbar itself, so the
//! effect costs a few hundred kilobytes and no graphics card.

use crate::painter::{bx, round_rect_distance, Box2};
use crate::theme::{Theme, DARK, LIGHT};
use teach_core::color::Color;
use teach_core::geom::{pt, IRect, Point};
use teach_core::image::Image;
use teach_core::parallel::in_bands;
use teach_core::raster::over;

/// Room around every glass body for its shadow, in units.
pub const MARGIN: f32 = 14.0;

/// How a piece of glass looks.
#[derive(Clone, Copy, Debug)]
pub struct Glass {
    pub radius: f32,
    /// 0 is clear, 1 is painted over. Panels with text need more.
    pub tint: f32,
    /// Where the pointer is; the glass shines there.
    pub light: Option<Point>,
}

/// What is behind the glass, already softened.
pub struct Backdrop {
    soft: Image,
    luminance: f32,
}

impl Backdrop {
    /// `behind` covers the glass and its margin, in pixels.
    pub fn new(mut behind: Image, scale: f32) -> Backdrop {
        let r = (5.0 * scale).round() as usize;
        for _ in 0..2 {
            blur_rows(&mut behind, r);
            blur_columns(&mut behind, r);
        }
        let sum: f64 = behind
            .data
            .iter()
            .map(|p| {
                let c = Color::from_pixel(*p);
                0.299 * c.r as f64 + 0.587 * c.g as f64 + 0.114 * c.b as f64
            })
            .sum();
        let luminance = (sum / behind.data.len().max(1) as f64 / 255.0) as f32;
        Backdrop {
            soft: behind,
            luminance,
        }
    }

    /// Picks the readable theme, reluctant to flip back and forth.
    pub fn theme(&self, current: Theme) -> Theme {
        let limit = if current.light { 0.46 } else { 0.6 };
        if self.luminance > limit {
            LIGHT
        } else {
            DARK
        }
    }

    fn at(&self, x: f32, y: f32) -> [f32; 3] {
        let img = &self.soft;
        let x = x.clamp(0.0, (img.w - 1) as f32) as i32;
        let y = y.clamp(0.0, (img.h - 1) as f32) as i32;
        let p = img.data[(y * img.w + x) as usize];
        [
            ((p >> 16) & 255) as f32,
            ((p >> 8) & 255) as f32,
            (p & 255) as f32,
        ]
    }
}

/// Lays `front` (icons and text) on glass. Without a backdrop the glass is
/// plain translucent, which is the fallback when the screen cannot be read.
pub fn compose(
    front: &Image,
    backdrop: Option<&Backdrop>,
    glass: Glass,
    theme: &Theme,
    scale: f32,
) -> Image {
    let mut out = Image::new(front.w, front.h);
    let (w, h) = (front.w as f32 / scale, front.h as f32 / scale);
    let body = bx(MARGIN, MARGIN, w - 2.0 * MARGIN, h - 2.0 * MARGIN);
    let radius = glass.radius.min(body.w / 2.0).min(body.h / 2.0);
    let width = front.w as usize;
    let area = IRect::of_size(front.w, front.h);
    in_bands(&mut out.data, width, area, 40_000, |rows, band| {
        for (y, row) in (band.y0..).zip(rows.chunks_exact_mut(width)) {
            let above = &front.data[y as usize * width..(y as usize + 1) * width];
            for (x, (px, front)) in row.iter_mut().zip(above).enumerate() {
                let p = pt((x as f32 + 0.5) / scale, (y as f32 + 0.5) / scale);
                let lit = glass_pixel(p, body, radius, backdrop, glass, theme, scale);
                *px = over(*front, lit);
            }
        }
    });
    out
}

fn glass_pixel(
    p: Point,
    body: Box2,
    radius: f32,
    backdrop: Option<&Backdrop>,
    glass: Glass,
    theme: &Theme,
    scale: f32,
) -> u32 {
    let d = round_rect_distance(body, radius, p);
    let shadow = shadow(p, body, radius);
    let cover = (0.5 - d * scale).clamp(0.0, 1.0);
    if cover <= 0.0 {
        return Color::BLACK.with_alpha(shadow);
    }
    let inside = (-d).max(0.0);
    // Outward direction of the closest edge.
    let e = 0.6;
    let nx = round_rect_distance(body, radius, p + pt(e, 0.0))
        - round_rect_distance(body, radius, p - pt(e, 0.0));
    let ny = round_rect_distance(body, radius, p + pt(0.0, e))
        - round_rect_distance(body, radius, p - pt(0.0, e));
    let n = nx.hypot(ny).max(1e-3);
    let (nx, ny) = (nx / n, ny / n);

    let tint = [theme.tint.r, theme.tint.g, theme.tint.b].map(f32::from);
    let (mut rgb, alpha) = match backdrop {
        Some(b) => {
            // The rim is a lens: it shows what lies deeper inside, squeezed,
            // and splits colors a little.
            let rim = (1.0 - inside / 11.0).max(0.0);
            let bend = rim * rim * 20.0;
            let sample =
                |k: f32| b.at((p.x - nx * bend * k) * scale, (p.y - ny * bend * k) * scale);
            let (r, g, bl) = (sample(0.86), sample(1.0), sample(1.14));
            let seen = [r[0], g[1], bl[2]];
            let grey = 0.3 * seen[0] + 0.59 * seen[1] + 0.11 * seen[2];
            // Glass makes colors behind it richer.
            let rich = seen.map(|c| grey + (c - grey) * 1.35);
            let t = glass.tint * (1.0 - 0.45 * rim);
            ([0, 1, 2].map(|i| rich[i] + (tint[i] - rich[i]) * t), 1.0)
        }
        None => (tint, 0.6 + 0.35 * glass.tint),
    };

    let mut light = 0.0;
    // Soft sheen falling from the top.
    let fall = ((p.y - body.y) / body.h.min(120.0)).clamp(0.0, 1.0);
    light += 0.13 * (1.0 - fall).powi(2);
    // Two bright arcs on the rim, facing and opposite to the light.
    let facing = -(nx * 0.55 + ny * 0.83);
    let arc = facing.max(0.0).powf(1.6) + 0.7 * (-facing).max(0.0).powf(2.2);
    let line = (1.0 - (inside - 0.7).abs() / 0.9).max(0.0);
    light += line * (0.22 + 0.75 * arc);
    // The glow just under it gives the rim its thickness.
    light += 0.20 * arc * (1.0 - inside / 6.0).max(0.0);
    if let Some(q) = glass.light {
        let r = p.distance(q) / 46.0;
        light += (0.16 + 0.5 * line) * (-r * r * 2.0).exp();
    }
    let light = light.min(1.0);
    for c in &mut rgb {
        *c += (255.0 - *c) * light;
    }
    // A dark hairline keeps white glass visible on a white page.
    let hair = (1.0 - inside / 0.8).max(0.0) * if theme.light { 0.22 } else { 0.35 };
    let c = rgb.map(|c| (c * (1.0 - hair)).clamp(0.0, 255.0) as u8);
    let color = teach_core::color::rgb(c[0], c[1], c[2]);
    let a = (alpha + (1.0 - alpha) * light) * cover;
    over(
        color.with_alpha((a * 255.0) as u32),
        Color::BLACK.with_alpha(shadow),
    )
}

fn shadow(p: Point, body: Box2, radius: f32) -> u32 {
    let d = round_rect_distance(body, radius, p - pt(0.0, 3.0));
    let t = (1.0 - d.max(0.0) / (MARGIN - 3.0)).max(0.0);
    (t * t * 62.0) as u32
}

fn blur_rows(img: &mut Image, r: usize) {
    let w = img.w as usize;
    let mut line = vec![0u32; w];
    for row in img.data.chunks_exact_mut(w) {
        line.copy_from_slice(row);
        blur_line(&line, r, |i, p| row[i] = p);
    }
}

fn blur_columns(img: &mut Image, r: usize) {
    let (w, h) = (img.w as usize, img.h as usize);
    let mut line = vec![0u32; h];
    for x in 0..w {
        for y in 0..h {
            line[y] = img.data[y * w + x];
        }
        blur_line(&line, r, |i, p| img.data[i * w + x] = p);
    }
}

/// Running average over `2r + 1` pixels, repeating the ends.
fn blur_line(line: &[u32], r: usize, mut put: impl FnMut(usize, u32)) {
    let n = line.len();
    if n == 0 {
        return;
    }
    let at = |i: isize| line[i.clamp(0, n as isize - 1) as usize];
    let split = |p: u32| [(p >> 16) & 255, (p >> 8) & 255, p & 255];
    let mut sum = [0u32; 3];
    for i in -(r as isize)..=r as isize {
        for (s, c) in sum.iter_mut().zip(split(at(i))) {
            *s += c;
        }
    }
    let k = 2 * r as u32 + 1;
    for i in 0..n {
        put(
            i,
            0xFF00_0000 | ((sum[0] / k) << 16) | ((sum[1] / k) << 8) | (sum[2] / k),
        );
        let (add, sub) = (
            split(at(i as isize + r as isize + 1)),
            split(at(i as isize - r as isize)),
        );
        for c in 0..3 {
            sum[c] = sum[c] + add[c] - sub[c];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glass_follows_what_is_behind() {
        let plain = |p: u32| {
            let mut i = Image::new(40, 40);
            i.data.fill(p);
            Backdrop::new(i, 1.0)
        };
        assert!(plain(0xFFFF_FFFF).theme(DARK).light);
        assert!(!plain(0xFF10_1010).theme(LIGHT).light);
        // Mid grey keeps whatever is shown.
        assert!(plain(0xFF88_8888).theme(LIGHT).light);
        assert!(!plain(0xFF88_8888).theme(DARK).light);
    }

    #[test]
    fn blur_keeps_flat_areas_flat() {
        let mut i = Image::new(30, 20);
        i.data.fill(0xFF12_3456);
        let b = Backdrop::new(i, 2.0);
        assert!(b.soft.data.iter().all(|p| *p == 0xFF12_3456));
    }
}
