//! Anti-aliased coverage masks and the pixel blending on top of them.
//!
//! A stroke is stamped as a chain of capsules whose coverage is combined with
//! `max`, so joints never show, a translucent pen never darkens over itself,
//! and a line can grow one segment at a time without redrawing the rest.

use crate::brush::{glow_reach, BrushSpec, Nib, Texture};
use crate::color::{mul255, Color};
use crate::geom::{pt, IRect, Point};
use crate::smoothing::InkPoint;

/// 8-bit coverage over a rectangle of pixels.
pub struct Mask {
    rect: IRect,
    data: Vec<u8>,
}

impl Mask {
    pub fn new(rect: IRect) -> Mask {
        Mask {
            rect,
            data: vec![0; rect.area()],
        }
    }

    pub fn rect(&self) -> IRect {
        self.rect
    }

    #[inline]
    pub fn row(&self, y: i32, x0: i32, x1: i32) -> &[u8] {
        let s = (y - self.rect.y0) as usize * self.rect.width() as usize;
        &self.data[s + (x0 - self.rect.x0) as usize..s + (x1 - self.rect.x0) as usize]
    }

    pub fn clear(&mut self, r: IRect) {
        let r = r.intersect(&self.rect);
        for y in r.y0..r.y1 {
            self.row_mut(y, r.x0, r.x1).fill(0);
        }
    }

    #[inline]
    fn row_mut(&mut self, y: i32, x0: i32, x1: i32) -> &mut [u8] {
        let s = (y - self.rect.y0) as usize * self.rect.width() as usize;
        &mut self.data[s + (x0 - self.rect.x0) as usize..s + (x1 - self.rect.x0) as usize]
    }

    /// Raises the coverage of one pixel (used for glyphs).
    pub fn plot(&mut self, x: i32, y: i32, coverage: f32) {
        if self.rect.contains(x, y) {
            let v = (coverage.clamp(0.0, 1.0) * 255.0) as u8;
            let px = &mut self.row_mut(y, x, x + 1)[0];
            *px = (*px).max(v);
        }
    }

    /// Stamps a segment with round or flat ends. Returns the touched pixels.
    pub fn capsule(&mut self, a: InkPoint, b: InkPoint, nib: Nib, glow: bool) -> IRect {
        // A long diagonal has a huge bounding box; short pieces do not.
        let len = a.p.distance(b.p);
        let pieces = (len / 48.0).ceil().max(1.0) as usize;
        let at = |t: f32| InkPoint {
            p: a.p.lerp(b.p, t),
            r: a.r + (b.r - a.r) * t,
        };
        let mut touched = IRect::EMPTY;
        for i in 0..pieces {
            let (t0, t1) = (i as f32 / pieces as f32, (i + 1) as f32 / pieces as f32);
            touched = touched.union(&self.capsule_piece(at(t0), at(t1), nib, glow));
        }
        touched
    }

    fn capsule_piece(&mut self, a: InkPoint, b: InkPoint, nib: Nib, glow: bool) -> IRect {
        let r_max = a.r.max(b.r);
        let halo = if glow { glow_reach(r_max) } else { 0.0 };
        let ext = r_max + halo + 1.0;
        let area = IRect::new(
            (a.p.x.min(b.p.x) - ext).floor() as i32,
            (a.p.y.min(b.p.y) - ext).floor() as i32,
            (a.p.x.max(b.p.x) + ext).ceil() as i32 + 1,
            (a.p.y.max(b.p.y) + ext).ceil() as i32 + 1,
        )
        .intersect(&self.rect);
        if area.is_empty() {
            return area;
        }

        // A flat nib is a round one in a rotated, squeezed space.
        let (sin, cos, squeeze) = match nib {
            Nib::Round => (0.0, 1.0, 1.0),
            Nib::Flat { angle, ratio } => {
                let (s, c) = angle.sin_cos();
                (s, c, 1.0 / ratio.max(1.2 / r_max.max(1.2)))
            }
        };
        let fwd = |p: Point| pt(p.x * cos + p.y * sin, (p.y * cos - p.x * sin) * squeeze);
        let (ta, tb) = (fwd(a.p), fwd(b.p));
        let ab = tb - ta;
        let inv_len2 = 1.0 / (ab.x * ab.x + ab.y * ab.y).max(1e-6);
        // Hairlines fade instead of breaking up into dots.
        let faint = (r_max * 2.0).min(1.0);

        for y in area.y0..area.y1 {
            let row = self.row_mut(y, area.x0, area.x1);
            for (i, px) in row.iter_mut().enumerate() {
                if *px == 255 {
                    continue;
                }
                let p = fwd(pt((area.x0 + i as i32) as f32 + 0.5, y as f32 + 0.5));
                let ap = p - ta;
                let t = ((ap.x * ab.x + ap.y * ab.y) * inv_len2).clamp(0.0, 1.0);
                let n = ap - ab * t;
                let r = (a.r + (b.r - a.r) * t).max(0.5);
                let dist = (n.x * n.x + n.y * n.y).sqrt();
                let mut d = dist - r;
                if squeeze != 1.0 && dist > 1e-3 {
                    // Back to real pixels along the direction of the edge.
                    d /= (n.x / dist).hypot(n.y / dist * squeeze);
                }
                let mut v = (0.5 - d).clamp(0.0, 1.0) * faint;
                if glow && d < halo {
                    let h = 1.0 - (d / halo).max(0.0);
                    v = v.max(0.55 * h * h);
                }
                let v = (v * 255.0 + 0.5) as u8;
                if v > *px {
                    *px = v;
                }
            }
        }
        area
    }

    /// Stamps a run of points as straight segments.
    pub fn polyline(&mut self, points: &[InkPoint], nib: Nib, glow: bool) -> IRect {
        match points {
            [] => IRect::EMPTY,
            [dot] => self.capsule(*dot, *dot, nib, glow),
            _ => points.windows(2).fold(IRect::EMPTY, |r, w| {
                r.union(&self.capsule(w[0], w[1], nib, glow))
            }),
        }
    }
}

/// How a mask turns into paint.
#[derive(Clone, Copy, Debug)]
pub struct Paint {
    pub color: Color,
    pub opacity: f32,
    pub texture: Texture,
    pub erase: bool,
    /// Canvas position of pixel (0, 0) and pixel size, to anchor the grain.
    pub origin: Point,
    pub unit: f32,
}

impl Paint {
    pub fn solid(color: Color) -> Paint {
        Paint {
            color,
            opacity: 1.0,
            texture: Texture::Solid,
            erase: false,
            origin: pt(0.0, 0.0),
            unit: 1.0,
        }
    }

    pub fn brush(color: Color, spec: &BrushSpec) -> Paint {
        Paint {
            opacity: spec.opacity,
            texture: spec.texture,
            ..Paint::solid(color)
        }
    }

    /// Paints one row of premultiplied pixels starting at pixel (`x`, `y`).
    pub fn apply_row(&self, dst: &mut [u32], coverage: &[u8], x: i32, y: i32) {
        let opacity = (self.opacity * 255.0).round() as u32;
        for (i, (px, &cov)) in dst.iter_mut().zip(coverage).enumerate() {
            if cov == 0 {
                continue;
            }
            let mut a = cov as u32;
            let mut color = self.color;
            match self.texture {
                Texture::Solid => {}
                Texture::Grain => {
                    let wx = self.origin.x + (x + i as i32) as f32 * self.unit;
                    let wy = self.origin.y + y as f32 * self.unit;
                    a = mul255(a, (grain(wx, wy) * 255.0) as u32);
                }
                Texture::Glow => {
                    let core = ((a as f32 / 255.0 - 0.6) / 0.4).clamp(0.0, 1.0);
                    color = color.mix(Color::WHITE, 0.55 * core);
                }
            }
            a = mul255(a, opacity);
            *px = if self.erase {
                scale(*px, 255 - a)
            } else {
                over(color.with_alpha(a), *px)
            };
        }
    }
}

/// Premultiplied source-over.
#[inline]
pub fn over(src: u32, dst: u32) -> u32 {
    match src >> 24 {
        255 => src,
        0 => dst,
        a => src + scale(dst, 255 - a),
    }
}

/// Multiplies all four channels by `k`/255.
#[inline]
pub fn scale(p: u32, k: u32) -> u32 {
    let rb = (p & 0x00FF_00FF) * k + 0x0080_0080;
    let ag = ((p >> 8) & 0x00FF_00FF) * k + 0x0080_0080;
    let rb = ((rb + ((rb >> 8) & 0x00FF_00FF)) >> 8) & 0x00FF_00FF;
    let ag = (ag + ((ag >> 8) & 0x00FF_00FF)) & 0xFF00_FF00;
    rb | ag
}

/// Paper tooth: two octaves of value noise turned into soft speckles.
fn grain(x: f32, y: f32) -> f32 {
    let n = 0.6 * value_noise(x * 0.9, y * 0.9) + 0.4 * value_noise(x * 0.35 + 9.0, y * 0.35);
    ((n - 0.28) * 3.2).clamp(0.12, 1.0)
}

fn value_noise(x: f32, y: f32) -> f32 {
    let (xi, yi) = (x.floor(), y.floor());
    let (fx, fy) = (x - xi, y - yi);
    let h = |dx: i32, dy: i32| {
        let mut n = (xi as i32 + dx)
            .wrapping_mul(374_761_393)
            .wrapping_add((yi as i32 + dy).wrapping_mul(668_265_263)) as u32;
        n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
        ((n ^ (n >> 16)) & 0xFFFF) as f32 / 65535.0
    };
    let top = h(0, 0) + (h(1, 0) - h(0, 0)) * fx;
    let bottom = h(0, 1) + (h(1, 1) - h(0, 1)) * fx;
    top + (bottom - top) * fy
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(x: f32, y: f32, r: f32) -> InkPoint {
        InkPoint { p: pt(x, y), r }
    }

    #[test]
    fn capsule_covers_its_core_only() {
        let mut m = Mask::new(IRect::of_size(100, 40));
        m.capsule(ip(10.0, 20.0, 5.0), ip(90.0, 20.0, 5.0), Nib::Round, false);
        assert_eq!(m.row(20, 50, 51)[0], 255);
        assert_eq!(m.row(5, 50, 51)[0], 0);
        assert_eq!(m.row(20, 0, 1)[0], 0);
    }

    #[test]
    fn capsule_is_clipped_not_panicking() {
        let mut m = Mask::new(IRect::new(10, 10, 20, 20));
        m.capsule(
            ip(-500.0, -500.0, 9.0),
            ip(500.0, 500.0, 9.0),
            Nib::Round,
            true,
        );
        assert_eq!(m.row(15, 15, 16)[0], 255);
    }

    #[test]
    fn flat_nib_is_thin_along_its_edge() {
        let nib = Nib::Flat {
            angle: 0.0,
            ratio: 0.2,
        };
        let mut m = Mask::new(IRect::of_size(100, 100));
        m.capsule(ip(50.0, 50.0, 20.0), ip(50.0, 50.0, 20.0), nib, false);
        assert_eq!(m.row(50, 65, 66)[0], 255);
        assert_eq!(m.row(60, 50, 51)[0], 0);
    }

    #[test]
    fn blending_stays_premultiplied() {
        let half = Color::WHITE.with_alpha(128);
        let out = over(half, Color::BLACK.opaque());
        assert_eq!(out >> 24, 255);
        assert_eq!(out & 0xFF, 128);
        assert_eq!(scale(0xFFFF_FFFF, 0), 0);
        assert_eq!(scale(0xFF80_4020, 255), 0xFF80_4020);
    }
}
