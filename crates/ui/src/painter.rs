//! A tiny drawing kit for the interface, in device-independent units.

use crate::glass::MARGIN;
use crate::theme::{Theme, GLOW_A, GLOW_B};
use teach_core::brush::Nib;
use teach_core::color::Color;
use teach_core::geom::{pt, Bounds, IRect, Point, View};
use teach_core::image::Image;
use teach_core::raster::{over, Mask, Paint};
use teach_core::smoothing::InkPoint;
use teach_core::text;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Box2 {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

pub const fn bx(x: f32, y: f32, w: f32, h: f32) -> Box2 {
    Box2 { x, y, w, h }
}

impl Box2 {
    pub fn contains(&self, p: Point) -> bool {
        p.x >= self.x && p.x < self.x + self.w && p.y >= self.y && p.y < self.y + self.h
    }

    pub fn center(&self) -> Point {
        pt(self.x + self.w / 2.0, self.y + self.h / 2.0)
    }

    pub fn inset(&self, by: f32) -> Box2 {
        bx(
            self.x + by,
            self.y + by,
            self.w - 2.0 * by,
            self.h - 2.0 * by,
        )
    }
}

/// Paints the front of a piece of glass. Unit (0, 0) is the corner of the
/// glass itself; the picture is larger by [`MARGIN`] on every side.
pub struct Painter {
    pub image: Image,
    pub scale: f32,
    pub theme: Theme,
}

impl Painter {
    /// A transparent picture of `w`x`h` units.
    pub fn new(w: f32, h: f32, scale: f32, theme: Theme) -> Painter {
        let px = |v: f32| ((v + 2.0 * MARGIN) * scale).ceil() as i32;
        Painter {
            image: Image::new(px(w), px(h)),
            scale,
            theme,
        }
    }

    fn full(&self) -> IRect {
        IRect::of_size(self.image.w, self.image.h)
    }

    /// Paints every pixel of a box with `f`, which returns color and coverage.
    pub fn shade(&mut self, area: Box2, f: impl Fn(Point) -> Option<(Color, f32)>) {
        let s = self.scale;
        let r = IRect::new(
            ((area.x + MARGIN) * s).floor() as i32,
            ((area.y + MARGIN) * s).floor() as i32,
            ((area.x + area.w + MARGIN) * s).ceil() as i32,
            ((area.y + area.h + MARGIN) * s).ceil() as i32,
        )
        .intersect(&self.full());
        for y in r.y0..r.y1 {
            for x in r.x0..r.x1 {
                let p = pt((x as f32 + 0.5) / s - MARGIN, (y as f32 + 0.5) / s - MARGIN);
                if let Some((color, cov)) = f(p) {
                    let a = (cov.clamp(0.0, 1.0) * 255.0) as u32;
                    let px = &mut self.image.data[(y * self.image.w + x) as usize];
                    *px = over(color.with_alpha(a), *px);
                }
            }
        }
    }

    pub fn round_rect(&mut self, b: Box2, radius: f32, color: Color, alpha: f32) {
        let s = self.scale;
        self.shade(b, |p| {
            let d = round_rect_distance(b, radius, p);
            Some((color, (0.5 - d * s).clamp(0.0, 1.0) * alpha))
        });
    }

    pub fn round_border(&mut self, b: Box2, radius: f32, width: f32, color: Color) {
        let s = self.scale;
        self.shade(b, |p| {
            let d = round_rect_distance(b, radius, p);
            let edge = (d + width / 2.0).abs() - width / 2.0;
            Some((color, (0.5 - edge * s).clamp(0.0, 1.0)))
        });
    }

    pub fn disc(&mut self, c: Point, r: f32, color: Color) {
        self.round_rect(bx(c.x - r, c.y - r, r * 2.0, r * 2.0), r, color, 1.0);
    }

    pub fn ring(&mut self, c: Point, r: f32, width: f32, color: Color) {
        self.round_border(bx(c.x - r, c.y - r, r * 2.0, r * 2.0), r, width, color);
    }

    pub fn line(&mut self, points: &[Point], width: f32, color: Color) {
        let ink: Vec<InkPoint> = points
            .iter()
            .map(|p| InkPoint {
                p: *p,
                r: width / 2.0,
            })
            .collect();
        self.ink(&ink, Nib::Round, &Paint::solid(color));
    }

    pub fn ink(&mut self, points: &[InkPoint], nib: Nib, paint: &Paint) {
        let scaled: Vec<InkPoint> = points
            .iter()
            .map(|q| InkPoint {
                p: (q.p + pt(MARGIN, MARGIN)) * self.scale,
                r: q.r * self.scale,
            })
            .collect();
        let reach = scaled.iter().fold(0.0, |m: f32, q| m.max(q.r))
            * if paint.glow { 3.5 } else { 1.0 }
            + 6.0;
        let Some(b) = Bounds::around(scaled.iter().map(|q| q.p)) else {
            return;
        };
        self.with_mask(b.inflate(reach), paint, |mask| {
            mask.polyline(&scaled, nib, paint.glow);
        });
    }

    /// Text centered vertically on `y`, starting at `x`.
    pub fn text(&mut self, s: &str, x: f32, y: f32, size: f32, color: Color) {
        let px = size * self.scale;
        let top = (y + MARGIN) * self.scale - text::line_height(px) / 2.0;
        let at = pt(((x + MARGIN) * self.scale).round(), top.round());
        let area = Bounds {
            min: at,
            max: at + text::measure(s, px),
        };
        self.with_mask(area.inflate(px * 0.3), &Paint::solid(color), |mask| {
            text::draw(mask, s, px, at)
        });
    }

    fn with_mask(&mut self, area: Bounds, paint: &Paint, stamp: impl FnOnce(&mut Mask)) {
        let area = View::default()
            .bounds_to_pixels(area)
            .intersect(&self.full());
        if area.is_empty() {
            return;
        }
        let mut mask = Mask::new(area);
        stamp(&mut mask);
        let w = self.image.w as usize;
        for y in area.y0..area.y1 {
            let s = y as usize * w;
            let row = &mut self.image.data[s + area.x0 as usize..s + area.x1 as usize];
            paint.apply_row(row, mask.row(y, area.x0, area.x1));
        }
    }

    /// Highlight of a selected thing: a lit gel with a bright upper edge.
    pub fn gel(&mut self, b: Box2, radius: f32) {
        let s = self.scale;
        self.shade(b, |p| {
            let d = round_rect_distance(b, radius, p);
            let t = ((p.x - b.x) / b.w * 0.4 + (p.y - b.y) / b.h * 0.6).clamp(0.0, 1.0);
            let c = GLOW_A.mix(GLOW_B, t);
            let top = 1.0 - (p.y - b.y) / b.h;
            let rim = (1.0 - (d + 0.8).abs() / 1.0).max(0.0);
            let shine = 0.30 * top.powi(3) + rim * (0.25 + 0.5 * top);
            Some((
                c.mix(Color::WHITE, shine.min(0.9)),
                (0.5 - d * s).clamp(0.0, 1.0),
            ))
        });
    }

    /// A faint raised area under the pointer.
    pub fn hover(&mut self, b: Box2, radius: f32) {
        let (c, a) = if self.theme.light {
            (Color::BLACK, 0.08)
        } else {
            (Color::WHITE, 0.16)
        };
        self.round_rect(b, radius, c, a);
    }

    /// The current color, as a raised chip with a white rim.
    pub fn chip(&mut self, b: Box2, color: Color) {
        let px = 1.0 / self.scale;
        self.round_rect(b.inset(-0.8), 9.0, Color::BLACK, 0.3);
        self.round_rect(b, 8.5, Color::WHITE, 1.0);
        let inner = b.inset(2.2);
        self.shade(inner, |q| Some(gloss(color, q, inner, 6.5, px)));
    }

    /// A glossy drop of color.
    pub fn bead(&mut self, c: Point, r: f32, color: Color) {
        let s = self.scale;
        self.shade(bx(c.x - r, c.y - r, r * 2.0, r * 2.0), |p| {
            let q = (p - c) * (1.0 / r);
            let len = q.x.hypot(q.y);
            let cover = (0.5 - (len - 1.0) * r * s).clamp(0.0, 1.0);
            // Cap of light above, glow collected below. Restrained, so that
            // the color itself can still be judged.
            let cap = 1.0 - (q.x / 0.62).hypot((q.y + 0.52) / 0.34);
            let glow = (q.y * 0.9).max(0.0).powi(3) * len;
            let shine = 0.62 * cap.clamp(0.0, 1.0).sqrt() + 0.22 * glow;
            let shade = 0.24 * len.powi(6);
            let lit = color.mix(Color::BLACK, shade).mix(Color::WHITE, shine);
            Some((lit, cover))
        });
        let rim = if self.theme.light {
            (Color::BLACK, 0.18)
        } else {
            (Color::WHITE, 0.4)
        };
        self.shade(bx(c.x - r, c.y - r, r * 2.0, r * 2.0), |p| {
            let d = (p.distance(c) - r + 0.5).abs() - 0.5;
            Some((rim.0, (0.5 - d * s).clamp(0.0, 1.0) * rim.1))
        });
    }
}

/// Color and coverage of a rounded block of colored glass at `p`.
pub fn gloss(color: Color, p: Point, b: Box2, radius: f32, px: f32) -> (Color, f32) {
    let d = round_rect_distance(b, radius, p);
    let v = (p.y - b.y) / b.h;
    let top = (1.0 - v / 0.5).max(0.0);
    let rim = (1.0 - (d + 0.8).abs()).max(0.0) * (0.55 - 0.35 * v);
    let shine = 0.22 * top + 0.08 * v.max(0.0).powi(3) + rim;
    (color.mix(Color::WHITE, shine), 0.5 - d / px)
}

pub(crate) fn round_rect_distance(b: Box2, radius: f32, p: Point) -> f32 {
    let r = radius.min(b.w / 2.0).min(b.h / 2.0);
    let c = b.center();
    let qx = (p.x - c.x).abs() - (b.w / 2.0 - r);
    let qy = (p.y - c.y).abs() - (b.h / 2.0 - r);
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
}
