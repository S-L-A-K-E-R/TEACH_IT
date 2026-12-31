//! Turns a rough hand-drawn shape into a clean one.
//!
//! A wobbly circle around a word becomes a real circle. Lines, arrows,
//! rectangles and triangles work too.

use crate::geom::{pt, Bounds, Point};
use std::f32::consts::TAU;

/// Returns the clean outline, or `None` when the drawing is not a shape.
/// `smallest` is the size below which it is probably handwriting.
pub fn recognize(points: &[Point], smallest: f32) -> Option<Vec<Vec<Point>>> {
    let b = Bounds::around(points.iter().copied())?;
    let size = b.width().max(b.height());
    if points.len() < 4 || size < smallest {
        return None;
    }
    let length: f32 = points.windows(2).map(|w| w[0].distance(w[1])).sum();
    let (first, last) = (points[0], *points.last()?);

    if first.distance(last) > 0.92 * length {
        let end = snap_axis(first, last);
        return Some(vec![vec![first, end]]);
    }
    if let Some(arrow) = arrow(points) {
        return Some(arrow);
    }
    if first.distance(last) > 0.2 * length {
        return None;
    }

    if ellipse_error(points, b) < 0.085 {
        let c = b.center();
        // Nearly round means round.
        let (mut w, mut h) = (b.width() / 2.0, b.height() / 2.0);
        if (w / h - 1.0).abs() < 0.18 {
            w = (w + h) / 2.0;
            h = w;
        }
        let half = pt(w, h);
        return Some(vec![ellipse(c, half)]);
    }

    let mut corners = corners_of(points, size * 0.085);
    match corners.len() {
        3 => {
            corners.push(corners[0]);
            Some(vec![corners])
        }
        4 => {
            if is_upright(&corners) {
                corners = vec![b.min, pt(b.max.x, b.min.y), b.max, pt(b.min.x, b.max.y)];
            }
            corners.push(corners[0]);
            Some(vec![corners])
        }
        _ => None,
    }
}

fn ellipse(center: Point, half: Point) -> Vec<Point> {
    let n = ((half.x + half.y) as usize / 3).clamp(32, 240);
    (0..=n)
        .map(|i| {
            let (s, c) = ((i % n) as f32 / n as f32 * TAU).sin_cos();
            center + pt(c * half.x, s * half.y)
        })
        .collect()
}

/// A straight shaft whose end turns back into a small head, in one stroke.
fn arrow(points: &[Point]) -> Option<Vec<Vec<Point>>> {
    let start = points[0];
    let far = |i: usize| points[i].distance(start);
    let farthest = (0..points.len()).map(far).fold(0.0, f32::max);
    // The pen passes the tip several times; the shaft ends at the first one.
    let first = (0..points.len()).find(|&i| far(i) > farthest * 0.96)?;
    let tip_at = (first..points.len())
        .take_while(|&i| far(i) > farthest * 0.93)
        .max_by(|&i, &j| far(i).total_cmp(&far(j)))?;
    let tip = points[tip_at];
    let shaft = start.distance(tip);
    let along = tip - start;
    let bow = points[..=tip_at].iter().fold(0.0, |m: f32, p| {
        let q = *p - start;
        m.max((q.x * along.y - q.y * along.x).abs() / shaft.max(1.0))
    });
    let rest = &points[tip_at..];
    let reach = rest.iter().fold(0.0, |m: f32, p| m.max(p.distance(tip)));
    let back: f32 = rest.windows(2).map(|w| w[0].distance(w[1])).sum();
    // One barb there and back, and at least part of the other one.
    let head = reach > shaft * 0.06 && reach < shaft * 0.45 && back > reach * 2.2;
    if bow > shaft * 0.08 || !head {
        return None;
    }
    let tip = snap_axis(start, tip);
    let size = reach.clamp(shaft * 0.08, shaft * 0.3);
    let along = (start - tip) * (size / shaft);
    let barb = |angle: f32| {
        let (s, c) = angle.sin_cos();
        tip + pt(along.x * c - along.y * s, along.x * s + along.y * c)
    };
    Some(vec![vec![start, tip], vec![barb(0.5), tip, barb(-0.5)]])
}

fn snap_axis(a: Point, b: Point) -> Point {
    let d = b - a;
    if d.y.abs() < d.x.abs() * 0.06 {
        pt(b.x, a.y)
    } else if d.x.abs() < d.y.abs() * 0.06 {
        pt(a.x, b.y)
    } else {
        b
    }
}

/// Mean distance to the ellipse filling the bounds, relative to its radius.
fn ellipse_error(points: &[Point], b: Bounds) -> f32 {
    let c = b.center();
    let (rx, ry) = ((b.width() / 2.0).max(1.0), (b.height() / 2.0).max(1.0));
    if rx.min(ry) < rx.max(ry) * 0.12 {
        return f32::MAX;
    }
    let (mut sum, mut total) = (0.0, 0.0);
    for w in points.windows(2) {
        let step = w[0].distance(w[1]);
        let r = ((w[0].x - c.x) / rx).hypot((w[0].y - c.y) / ry);
        sum += (r - 1.0).abs() * step;
        total += step;
    }
    sum / f32::max(total, 1.0)
}

fn is_upright(corners: &[Point]) -> bool {
    (0..4).all(|i| {
        let d = corners[(i + 1) % 4] - corners[i];
        d.x.abs().min(d.y.abs()) < 0.22 * d.x.abs().max(d.y.abs())
    })
}

/// Corners of a closed stroke, starting anywhere on it.
fn corners_of(points: &[Point], tolerance: f32) -> Vec<Point> {
    // Split at the point farthest from the start, then at the point farthest
    // from that one: both are always real corners of a polygon.
    let farthest = |from: Point| {
        (0..points.len())
            .max_by(|&i, &j| {
                points[i]
                    .distance(from)
                    .total_cmp(&points[j].distance(from))
            })
            .unwrap_or(0)
    };
    let start = farthest(points[farthest(points[0])]);
    let ring: Vec<Point> = points[start..]
        .iter()
        .chain(&points[..=start])
        .copied()
        .collect();
    let far = (0..ring.len())
        .max_by(|&i, &j| {
            ring[i]
                .distance(ring[0])
                .total_cmp(&ring[j].distance(ring[0]))
        })
        .unwrap_or(0);
    let mut out = vec![ring[0]];
    split(&ring[..=far], tolerance, &mut out);
    split(&ring[far..], tolerance, &mut out);
    out.pop();
    // The gap between start and end of the stroke can leave a double corner.
    let near = tolerance * 2.0;
    let mut kept: Vec<Point> = Vec::new();
    for p in out {
        if kept.iter().all(|k| k.distance(p) > near) {
            kept.push(p);
        }
    }
    kept
}

/// Ramer-Douglas-Peucker; appends everything after the first point.
fn split(points: &[Point], tolerance: f32, out: &mut Vec<Point>) {
    let (a, b) = (points[0], points[points.len() - 1]);
    let ab = b - a;
    let len = ab.x.hypot(ab.y).max(1e-3);
    let (mut best, mut at) = (0.0, 0);
    for (i, p) in points.iter().enumerate() {
        let d = ((p.x - a.x) * ab.y - (p.y - a.y) * ab.x).abs() / len;
        if d > best {
            (best, at) = (d, i);
        }
    }
    if best > tolerance && at > 0 && at < points.len() - 1 {
        split(&points[..=at], tolerance, out);
        split(&points[at..], tolerance, out);
    } else {
        out.push(b);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Walks along corners with a repeatable hand wobble.
    fn wobbly(corners: &[Point]) -> Vec<Point> {
        let mut out = Vec::new();
        for w in corners.windows(2) {
            for i in 0..40 {
                let p = w[0].lerp(w[1], i as f32 / 40.0);
                let k = out.len() as f32;
                out.push(p + pt((k * 0.7).sin() * 2.5, (k * 0.9).cos() * 2.5));
            }
        }
        out
    }

    #[test]
    fn recognizes_a_rough_circle() {
        let pts: Vec<Point> = (0..95)
            .map(|i| {
                let t = i as f32 / 100.0 * std::f32::consts::TAU;
                let r = 100.0 + (t * 5.0).sin() * 4.0;
                pt(300.0 + r * t.cos(), 300.0 + r * 1.08 * t.sin())
            })
            .collect();
        let s = recognize(&pts, 24.0).expect("circle").remove(0);
        assert!(s.len() > 20);
        let c = pt(300.0, 300.0);
        assert!(s.iter().all(|p| (p.distance(c) - 104.0).abs() < 9.0));
    }

    #[test]
    fn recognizes_a_rough_rectangle_and_triangle() {
        let o = pt(100.0, 100.0);
        let rect = [o, pt(400.0, 104.0), pt(396.0, 300.0), pt(102.0, 296.0), o];
        assert_eq!(
            recognize(&wobbly(&rect), 24.0).expect("rectangle")[0].len(),
            5
        );
        let tri = [o, pt(300.0, 320.0), pt(20.0, 300.0), o];
        assert_eq!(
            recognize(&wobbly(&tri), 24.0).expect("triangle")[0].len(),
            4
        );
    }

    #[test]
    fn a_shape_can_start_in_the_middle_of_a_side() {
        let rect = [
            pt(250.0, 100.0),
            pt(400.0, 100.0),
            pt(400.0, 300.0),
            pt(100.0, 300.0),
            pt(100.0, 100.0),
            pt(250.0, 100.0),
        ];
        assert_eq!(
            recognize(&wobbly(&rect), 24.0).expect("rectangle")[0].len(),
            5
        );
    }

    #[test]
    fn straightens_a_line_but_leaves_writing_alone() {
        let line = wobbly(&[pt(0.0, 0.0), pt(300.0, 8.0)]);
        assert_eq!(recognize(&line, 24.0).expect("line")[0].len(), 2);
        let wave: Vec<Point> = (0..100)
            .map(|i| pt(i as f32 * 4.0, (i as f32 * 0.4).sin() * 40.0))
            .collect();
        assert!(recognize(&wave, 24.0).is_none());
    }

    #[test]
    fn recognizes_an_arrow_drawn_in_one_stroke() {
        let tip = pt(300.0, 100.0);
        let drawn = wobbly(&[pt(50.0, 104.0), tip, pt(260.0, 75.0), tip, pt(262.0, 128.0)]);
        assert_eq!(recognize(&drawn, 24.0).expect("arrow").len(), 2);
        // A tick has a short and a long arm, but no head.
        let tick = wobbly(&[pt(0.0, 0.0), pt(40.0, 60.0), pt(160.0, -120.0)]);
        assert!(recognize(&tick, 24.0).is_none());
    }

    #[test]
    fn small_circles_are_letters() {
        let o: Vec<Point> = ellipse(pt(50.0, 50.0), pt(20.0, 24.0));
        assert!(recognize(&o, 24.0).is_some());
        assert!(recognize(&o, 110.0).is_none());
    }
}
