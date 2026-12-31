//! The color flower.
//!
//! One gesture picks both hue and depth: around the flower for the hue, from
//! the pale heart to the dark tips for the depth. It is built on perceptual
//! color, so a step always looks like the same step whatever the hue.

use std::f32::consts::TAU;
use std::sync::OnceLock;
use teach_core::color::{Color, Oklch};
use teach_core::geom::{pt, Point};

const PETALS: f32 = 12.0;
const LIGHT: f32 = 0.99;
const DARK: f32 = 0.27;
/// Above 1, bright colors get more room than dark ones.
const BLOOM: f32 = 1.45;

/// A place in the flower. `depth` and `vivid` go from 0 to 1. The flower
/// itself only shows fully vivid colors; the others are its softer versions.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Petal {
    pub hue: f32,
    pub depth: f32,
    pub vivid: f32,
}

impl Petal {
    pub fn color(self) -> Color {
        let l = LIGHT + (DARK - LIGHT) * self.depth.powf(BLOOM);
        Oklch {
            l,
            c: chroma(l, self.hue) * self.vivid,
            h: self.hue,
        }
        .to_color()
    }

    /// The place closest to a color. Greys have no hue of their own, so they
    /// keep the one from `before`.
    pub fn nearest(color: Color, before: Petal) -> Petal {
        let o = color.to_oklch();
        let grey = o.c < 0.012;
        let max = Oklch::max_chroma(o.l, o.h);
        Petal {
            hue: if grey { before.hue } else { o.h },
            depth: ((o.l - LIGHT) / (DARK - LIGHT))
                .clamp(0.0, 1.0)
                .powf(1.0 / BLOOM),
            vivid: if grey {
                0.0
            } else {
                (o.c / max.max(0.001)).clamp(0.0, 1.0)
            },
        }
    }

    /// The same color fading to grey.
    pub fn softer(self) -> [Color; 6] {
        [1.0, 0.75, 0.55, 0.36, 0.18, 0.0].map(|vivid| Petal { vivid, ..self }.color())
    }

    /// Colors that go well with this one.
    pub fn companions(self) -> [Color; 5] {
        [0.5, 1.0 / 3.0, -1.0 / 3.0, 1.0 / 12.0, -1.0 / 12.0].map(|turn| {
            Petal {
                hue: (self.hue + turn * TAU).rem_euclid(TAU),
                depth: self.depth.clamp(0.25, 0.7),
                vivid: 1.0,
            }
            .color()
        })
    }
}

/// Most vivid chroma, from a table: the flower asks for it at every pixel.
fn chroma(l: f32, hue: f32) -> f32 {
    const H: usize = 180;
    const L: usize = 80;
    static TABLE: OnceLock<Vec<f32>> = OnceLock::new();
    let table = TABLE.get_or_init(|| {
        (0..=L)
            .flat_map(|y| (0..H).map(move |x| (y, x)))
            .map(|(y, x)| Oklch::max_chroma(y as f32 / L as f32, x as f32 / H as f32 * TAU))
            .collect()
    });
    let (y, x) = (l.clamp(0.0, 0.9999) * L as f32, hue / TAU * H as f32);
    let (y0, x0) = (y as usize, x as usize);
    let at = |y: usize, x: usize| table[y * H + x % H];
    let row = |y: usize| at(y, x0) + (at(y, x0 + 1) - at(y, x0)) * x.fract();
    row(y0) + (row(y0 + 1) - row(y0)) * y.fract()
}

/// Edge of the flower at an angle, relative to its radius.
fn edge(angle: f32) -> f32 {
    0.955 + 0.045 * (angle * PETALS).cos()
}

/// Place under `p`, relative to the center, for a flower of radius `r`.
/// Outside the flower it sticks to the closest edge.
pub fn at(p: Point, r: f32) -> Petal {
    let angle = p.y.atan2(p.x);
    Petal {
        hue: angle.rem_euclid(TAU),
        depth: (p.x.hypot(p.y) / (r * edge(angle))).min(1.0),
        vivid: 1.0,
    }
}

pub fn position(petal: Petal, r: f32) -> Point {
    let (s, c) = petal.hue.sin_cos();
    pt(c, s) * (petal.depth * r * edge(petal.hue))
}

/// Color and coverage of the flower at `p` relative to the center.
pub fn shade(p: Point, r: f32, px: f32) -> Option<(Color, f32)> {
    let angle = p.y.atan2(p.x);
    let reach = r * edge(angle);
    let d = p.x.hypot(p.y) - reach;
    if d > px {
        return None;
    }
    let mut c = at(p, r).color();
    // Thin veins between petals, fading towards the heart.
    let vein = (0.5 - 0.5 * (angle * PETALS).cos()).powi(24);
    let far = (p.x.hypot(p.y) / r).powi(3);
    c = c.mix(Color::BLACK, 0.16 * vein * far);
    // Light from above, as on the rest of the glass.
    let gloss = (-(p.y / r) - 0.35).max(0.0) * (1.0 - far) * 0.35;
    Some((c.mix(Color::WHITE, gloss), 0.5 - d / px))
}

#[cfg(test)]
mod tests {
    use super::*;
    use teach_core::color::rgb;

    #[test]
    fn finds_back_the_colors_it_shows() {
        let start = Petal {
            hue: 1.0,
            depth: 0.5,
            vivid: 1.0,
        };
        for c in [
            rgb(229, 57, 53),
            rgb(30, 136, 229),
            rgb(90, 120, 80),
            rgb(128, 128, 128),
        ] {
            let d = Petal::nearest(c, start).color();
            assert!(c.r.abs_diff(d.r) < 6 && c.g.abs_diff(d.g) < 6 && c.b.abs_diff(d.b) < 6);
        }
    }

    #[test]
    fn position_and_at_are_inverse() {
        let p = Petal {
            hue: 2.0,
            depth: 0.6,
            vivid: 0.8,
        };
        let q = at(position(p, 100.0), 100.0);
        assert!((p.hue - q.hue).abs() < 1e-3 && (p.depth - q.depth).abs() < 1e-3);
    }
}
