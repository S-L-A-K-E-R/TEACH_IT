//! Ready-made shapes, each described as straight center lines.

use crate::geom::{pt, Point};
use serde::{Deserialize, Serialize};
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, TAU};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShapeKind {
    Line,
    Arrow,
    DoubleArrow,
    Rectangle,
    Ellipse,
    Triangle,
    Diamond,
    Star,
    Axes,
}

impl ShapeKind {
    pub const ALL: [ShapeKind; 9] = [
        ShapeKind::Line,
        ShapeKind::Arrow,
        ShapeKind::DoubleArrow,
        ShapeKind::Rectangle,
        ShapeKind::Ellipse,
        ShapeKind::Triangle,
        ShapeKind::Diamond,
        ShapeKind::Star,
        ShapeKind::Axes,
    ];

    pub fn name(self) -> &'static str {
        match self {
            ShapeKind::Line => "Line",
            ShapeKind::Arrow => "Arrow",
            ShapeKind::DoubleArrow => "Double arrow",
            ShapeKind::Rectangle => "Rectangle",
            ShapeKind::Ellipse => "Circle",
            ShapeKind::Triangle => "Triangle",
            ShapeKind::Diamond => "Diamond",
            ShapeKind::Star => "Star",
            ShapeKind::Axes => "Graph axes",
        }
    }

    fn is_linear(self) -> bool {
        matches!(
            self,
            ShapeKind::Line | ShapeKind::Arrow | ShapeKind::DoubleArrow
        )
    }

    /// Applies the Shift key: straight angles for lines, equal sides for the rest.
    pub fn constrain(self, a: Point, b: Point) -> Point {
        let d = b - a;
        if self.is_linear() {
            let len = d.x.hypot(d.y);
            let step = FRAC_PI_4 / 3.0;
            let angle = (d.y.atan2(d.x) / step).round() * step;
            a + pt(angle.cos(), angle.sin()) * len
        } else {
            let side = d.x.abs().max(d.y.abs());
            a + pt(side.copysign(d.x), side.copysign(d.y))
        }
    }

    /// Center lines of the shape dragged from `a` to `b`, for a pen `width`.
    /// The first line is the main one; arrow heads follow.
    pub fn outline(self, a: Point, b: Point, width: f32) -> Vec<Vec<Point>> {
        let mid = a.lerp(b, 0.5);
        let half = pt((b.x - a.x).abs() / 2.0, (b.y - a.y).abs() / 2.0);
        let (top, bottom) = (a.y.min(b.y), a.y.max(b.y));
        let (left, right) = (a.x.min(b.x), a.x.max(b.x));
        match self {
            ShapeKind::Line => vec![vec![a, b]],
            ShapeKind::Arrow => vec![vec![a, b], head(a, b, width)],
            ShapeKind::DoubleArrow => vec![vec![a, b], head(a, b, width), head(b, a, width)],
            ShapeKind::Rectangle => vec![closed(vec![
                pt(left, top),
                pt(right, top),
                pt(right, bottom),
                pt(left, bottom),
            ])],
            ShapeKind::Ellipse => {
                let n = ((half.x + half.y) as usize / 3).clamp(32, 240);
                vec![closed(
                    (0..n)
                        .map(|i| {
                            let (s, c) = (i as f32 / n as f32 * TAU).sin_cos();
                            mid + pt(c * half.x, s * half.y)
                        })
                        .collect(),
                )]
            }
            ShapeKind::Triangle => vec![closed(vec![
                pt(mid.x, top),
                pt(right, bottom),
                pt(left, bottom),
            ])],
            ShapeKind::Diamond => vec![closed(vec![
                pt(mid.x, top),
                pt(right, mid.y),
                pt(mid.x, bottom),
                pt(left, mid.y),
            ])],
            ShapeKind::Star => vec![closed(
                (0..10)
                    .map(|i| {
                        let k = if i % 2 == 0 { 1.0 } else { 0.42 };
                        let (s, c) = (i as f32 * TAU / 10.0 - FRAC_PI_2).sin_cos();
                        mid + pt(c * half.x * k, s * half.y * k)
                    })
                    .collect(),
            )],
            ShapeKind::Axes => {
                let o = pt(left, bottom);
                let (x, y) = (pt(right, bottom), pt(left, top));
                vec![vec![y, o, x], head(o, x, width), head(o, y, width)]
            }
        }
    }
}

fn closed(mut points: Vec<Point>) -> Vec<Point> {
    points.push(points[0]);
    points
}

fn head(from: Point, tip: Point, width: f32) -> Vec<Point> {
    let len = from.distance(tip);
    if len < 1.0 {
        return vec![tip];
    }
    let size = (width * 3.0 + 8.0).min(len * 0.6);
    let back = (from - tip) * (size / len);
    let turn = |angle: f32| {
        let (s, c) = angle.sin_cos();
        tip + pt(back.x * c - back.y * s, back.x * s + back.y * c)
    };
    vec![turn(0.5), tip, turn(-0.5)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shift_makes_squares_and_straight_lines() {
        let p = ShapeKind::Rectangle.constrain(pt(0.0, 0.0), pt(-30.0, 80.0));
        assert_eq!(p, pt(-80.0, 80.0));
        let l = ShapeKind::Line.constrain(pt(0.0, 0.0), pt(100.0, 4.0));
        assert!(l.y.abs() < 1e-3);
    }

    #[test]
    fn every_shape_survives_a_zero_size_drag() {
        for s in ShapeKind::ALL {
            for line in s.outline(pt(5.0, 5.0), pt(5.0, 5.0), 4.0) {
                assert!(line.iter().all(|p| p.x.is_finite() && p.y.is_finite()));
            }
        }
    }
}
