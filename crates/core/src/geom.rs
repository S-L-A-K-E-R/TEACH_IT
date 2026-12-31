//! Points, rectangles and the pan/zoom transform.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

pub const fn pt(x: f32, y: f32) -> Point {
    Point { x, y }
}

impl Point {
    pub fn lerp(self, other: Point, t: f32) -> Point {
        pt(
            self.x + (other.x - self.x) * t,
            self.y + (other.y - self.y) * t,
        )
    }

    pub fn distance(self, other: Point) -> f32 {
        (self.x - other.x).hypot(self.y - other.y)
    }
}

impl std::ops::Add for Point {
    type Output = Point;
    fn add(self, o: Point) -> Point {
        pt(self.x + o.x, self.y + o.y)
    }
}

impl std::ops::Sub for Point {
    type Output = Point;
    fn sub(self, o: Point) -> Point {
        pt(self.x - o.x, self.y - o.y)
    }
}

impl std::ops::Mul<f32> for Point {
    type Output = Point;
    fn mul(self, k: f32) -> Point {
        pt(self.x * k, self.y * k)
    }
}

/// Pixel rectangle; `x1`/`y1` are exclusive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IRect {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

impl IRect {
    pub const EMPTY: IRect = IRect {
        x0: 0,
        y0: 0,
        x1: 0,
        y1: 0,
    };

    pub const fn new(x0: i32, y0: i32, x1: i32, y1: i32) -> IRect {
        IRect { x0, y0, x1, y1 }
    }

    pub const fn of_size(w: i32, h: i32) -> IRect {
        IRect::new(0, 0, w, h)
    }

    pub fn is_empty(&self) -> bool {
        self.x1 <= self.x0 || self.y1 <= self.y0
    }

    pub fn width(&self) -> i32 {
        (self.x1 - self.x0).max(0)
    }

    pub fn height(&self) -> i32 {
        (self.y1 - self.y0).max(0)
    }

    pub fn area(&self) -> usize {
        self.width() as usize * self.height() as usize
    }

    pub fn intersect(&self, o: &IRect) -> IRect {
        let r = IRect::new(
            self.x0.max(o.x0),
            self.y0.max(o.y0),
            self.x1.min(o.x1),
            self.y1.min(o.y1),
        );
        if r.is_empty() {
            IRect::EMPTY
        } else {
            r
        }
    }

    pub fn union(&self, o: &IRect) -> IRect {
        if self.is_empty() {
            return *o;
        }
        if o.is_empty() {
            return *self;
        }
        IRect::new(
            self.x0.min(o.x0),
            self.y0.min(o.y0),
            self.x1.max(o.x1),
            self.y1.max(o.y1),
        )
    }

    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x0 && x < self.x1 && y >= self.y0 && y < self.y1
    }
}

/// Axis-aligned bounds in canvas coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub min: Point,
    pub max: Point,
}

impl Bounds {
    pub fn around(points: impl IntoIterator<Item = Point>) -> Option<Bounds> {
        let mut it = points.into_iter();
        let first = it.next()?;
        let mut b = Bounds {
            min: first,
            max: first,
        };
        for p in it {
            b.min = pt(b.min.x.min(p.x), b.min.y.min(p.y));
            b.max = pt(b.max.x.max(p.x), b.max.y.max(p.y));
        }
        Some(b)
    }

    pub fn inflate(self, by: f32) -> Bounds {
        Bounds {
            min: self.min - pt(by, by),
            max: self.max + pt(by, by),
        }
    }

    pub fn width(&self) -> f32 {
        self.max.x - self.min.x
    }

    pub fn height(&self) -> f32 {
        self.max.y - self.min.y
    }

    pub fn center(&self) -> Point {
        self.min.lerp(self.max, 0.5)
    }
}

/// Maps canvas coordinates to pixels: `pixel = canvas * scale + offset`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub scale: f32,
    pub offset: Point,
}

impl Default for View {
    fn default() -> Self {
        View {
            scale: 1.0,
            offset: pt(0.0, 0.0),
        }
    }
}

impl View {
    pub fn to_pixel(&self, p: Point) -> Point {
        p * self.scale + self.offset
    }

    pub fn to_canvas(&self, p: Point) -> Point {
        (p - self.offset) * (1.0 / self.scale)
    }

    /// Changes the scale while keeping the canvas point under `pixel` still.
    pub fn zoomed_at(&self, pixel: Point, scale: f32) -> View {
        let anchor = self.to_canvas(pixel);
        View {
            scale,
            offset: pixel - anchor * scale,
        }
    }

    /// Keeps an image of `w`x`h` covering the whole viewport of the same size.
    pub fn clamped_to_cover(&self, w: f32, h: f32) -> View {
        let scale = self.scale.max(1.0);
        View {
            scale,
            offset: pt(
                self.offset.x.clamp(w - w * scale, 0.0),
                self.offset.y.clamp(h - h * scale, 0.0),
            ),
        }
    }

    pub fn bounds_to_pixels(&self, b: Bounds) -> IRect {
        let a = self.to_pixel(b.min);
        let c = self.to_pixel(b.max);
        IRect::new(
            a.x.floor() as i32 - 1,
            a.y.floor() as i32 - 1,
            c.x.ceil() as i32 + 2,
            c.y.ceil() as i32 + 2,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_keeps_the_point_under_the_cursor() {
        let v = View::default().zoomed_at(pt(300.0, 200.0), 3.0);
        let p = v.to_pixel(pt(300.0, 200.0));
        assert!(p.distance(pt(300.0, 200.0)) < 1e-3);
        let back = v.to_canvas(v.to_pixel(pt(12.0, 34.0)));
        assert!(back.distance(pt(12.0, 34.0)) < 1e-3);
    }

    #[test]
    fn zoomed_image_never_shows_its_edges() {
        let v = View {
            scale: 2.0,
            offset: pt(500.0, -5000.0),
        }
        .clamped_to_cover(100.0, 80.0);
        assert_eq!(v.offset, pt(0.0, -80.0));
    }
}
