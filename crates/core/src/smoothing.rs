//! Real-time stroke smoothing.
//!
//! The visible tip is pulled towards the real pointer through two chained
//! low-pass filters. Hand tremor and the staircase of a mouse disappear while
//! the line stays under the user's control. The filters run on time, not on
//! the number of events, so a slow mouse and a fast tablet feel the same.

use crate::brush::BrushSpec;
use crate::geom::{pt, Point};
use serde::{Deserialize, Serialize};

/// One point of a finished center line, with the tip radius there.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct InkPoint {
    pub p: Point,
    pub r: f32,
}

/// Delay, in seconds, of the strongest smoothing setting.
const MAX_LAG: f32 = 0.11;
/// Integration step; keeps the filter stable after a pause.
const STEP: f32 = 0.004;
/// Pointer speed, in pixels per second, that counts as "fast".
const FAST: f32 = 2600.0;

pub struct StrokeBuilder {
    spec: BrushSpec,
    size: f32,
    /// Canvas units per screen pixel, so that zooming in keeps the same feel.
    unit: f32,
    tau: f32,
    target: Point,
    target_pressure: Option<f32>,
    stage: Point,
    tip: Point,
    pressure: Option<f32>,
    speed: f32,
    time: f64,
    travelled: f32,
    points: Vec<InkPoint>,
}

impl StrokeBuilder {
    /// `smoothing` goes from 0 (raw) to 1 (very steady).
    pub fn new(
        spec: BrushSpec,
        size: f32,
        unit: f32,
        smoothing: f32,
        start: Point,
        pressure: Option<f32>,
        time: f64,
    ) -> Self {
        let mut b = StrokeBuilder {
            spec,
            size,
            unit,
            tau: smoothing.clamp(0.0, 1.0) * MAX_LAG / 2.0,
            target: start,
            target_pressure: pressure,
            stage: start,
            tip: start,
            pressure,
            speed: 0.0,
            time,
            travelled: 0.0,
            points: Vec::with_capacity(128),
        };
        b.points.push(InkPoint {
            p: start,
            r: b.radius(),
        });
        b
    }

    pub fn points(&self) -> &[InkPoint] {
        &self.points
    }

    /// Feeds a pointer sample. Returns true if the line grew.
    pub fn push(&mut self, p: Point, pressure: Option<f32>, time: f64) -> bool {
        let grew = self.advance(time);
        self.target = p;
        self.target_pressure = pressure;
        if self.tau == 0.0 {
            self.stage = p;
            return self.step(STEP) || grew;
        }
        grew
    }

    /// Lets the tip catch up with the pointer as time passes.
    pub fn advance(&mut self, time: f64) -> bool {
        let mut left = ((time - self.time) as f32).clamp(0.0, 0.5);
        self.time = self.time.max(time);
        let mut grew = false;
        while left > 0.0 {
            let dt = left.min(STEP);
            grew |= self.step(dt);
            left -= dt;
        }
        grew
    }

    fn step(&mut self, dt: f32) -> bool {
        let k = if self.tau > 0.0 {
            1.0 - (-dt / self.tau).exp()
        } else {
            1.0
        };
        let before = self.tip;
        self.stage = self.stage.lerp(self.target, k);
        self.tip = self.tip.lerp(self.stage, k);
        self.pressure = match (self.pressure, self.target_pressure) {
            (Some(a), Some(b)) => Some(a + (b - a) * k.min(0.35)),
            (_, b) => b,
        };
        let moved = self.tip.distance(before) / self.unit;
        let speed = (moved / dt / FAST).min(1.0);
        self.speed += (speed - self.speed) * 0.08;
        self.emit(1.5 * self.unit)
    }

    fn emit(&mut self, spacing: f32) -> bool {
        let last = self.points[self.points.len() - 1].p;
        let d = self.tip.distance(last);
        if d < spacing || d == 0.0 {
            return false;
        }
        self.travelled += d;
        let r = self.radius();
        self.points.push(InkPoint { p: self.tip, r });
        true
    }

    fn radius(&self) -> f32 {
        let full = self.spec.radius(self.size, self.pressure, self.speed);
        let taper = self.spec.taper * self.size;
        if taper > 0.0 {
            full * taper_curve(self.travelled / taper)
        } else {
            full
        }
    }

    /// Ends the stroke exactly where the pointer was released.
    pub fn finish(mut self) -> Vec<InkPoint> {
        for _ in 0..200 {
            if self.tip.distance(self.target) < 0.4 * self.unit {
                break;
            }
            self.step(STEP);
        }
        self.tip = self.target;
        self.emit(0.0);
        if self.tau > 0.0 {
            relax(&mut self.points, self.unit);
        }
        let taper = self.spec.taper * self.size;
        if taper > 0.0 {
            taper_end(&mut self.points, taper);
        }
        self.points
    }
}

fn taper_curve(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    0.15 + 0.85 * (t * (2.0 - t))
}

fn taper_end(points: &mut [InkPoint], length: f32) {
    // A dot has no ends to sharpen.
    let mut from_end = 0.0;
    for i in (0..points.len()).rev() {
        if i + 1 < points.len() {
            from_end += points[i].p.distance(points[i + 1].p);
        }
        if from_end > length {
            break;
        }
        points[i].r *= taper_curve(from_end / length);
    }
}

/// A last light polish that evens out what is left of the tremor but keeps the
/// deliberate corners of letters and digits.
fn relax(points: &mut [InkPoint], unit: f32) {
    let n = points.len();
    if n < 5 {
        return;
    }
    let reach = 4;
    let corner: Vec<bool> = (0..n)
        .map(|i| {
            let a = points[i.saturating_sub(reach)].p;
            let b = points[i].p;
            let c = points[(i + reach).min(n - 1)].p;
            let (u, v) = (b - a, c - b);
            let len = u.x.hypot(u.y) * v.x.hypot(v.y);
            len > unit * unit && (u.x * v.x + u.y * v.y) / len < 0.6
        })
        .collect();
    for _ in 0..3 {
        let old: Vec<Point> = points.iter().map(|q| q.p).collect();
        for i in 1..n - 1 {
            if !corner[i] {
                points[i].p = pt(
                    (old[i - 1].x + 2.0 * old[i].x + old[i + 1].x) / 4.0,
                    (old[i - 1].y + 2.0 * old[i].y + old[i + 1].y) / 4.0,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brush::BrushKind;

    fn draw(smoothing: f32, jitter: f32) -> Vec<InkPoint> {
        let spec = BrushKind::Pen.spec();
        let mut b = StrokeBuilder::new(spec, 5.0, 1.0, smoothing, pt(0.0, 100.0), None, 0.0);
        for i in 1..=100 {
            let y = 100.0 + if i % 2 == 0 { jitter } else { -jitter };
            b.push(pt(i as f32 * 5.0, y), None, i as f64 * 0.008);
        }
        b.push(pt(500.0, 100.0), None, 0.808);
        b.finish()
    }

    fn roughness(points: &[InkPoint]) -> f32 {
        points
            .iter()
            .map(|q| (q.p.y - 100.0).abs())
            .fold(0.0, f32::max)
    }

    #[test]
    fn smoothing_removes_tremor() {
        let raw = roughness(&draw(0.0, 4.0));
        let smooth = roughness(&draw(0.5, 4.0));
        assert!(raw > 3.0);
        assert!(smooth < raw / 6.0, "raw {raw}, smooth {smooth}");
    }

    #[test]
    fn stroke_ends_where_the_pointer_was_released() {
        for s in [0.0, 0.5, 1.0] {
            let pts = draw(s, 0.0);
            assert!(pts.last().unwrap().p.distance(pt(500.0, 100.0)) < 0.5);
            assert_eq!(pts[0].p, pt(0.0, 100.0));
        }
    }

    #[test]
    fn a_click_is_a_dot() {
        let spec = BrushKind::Brush.spec();
        let b = StrokeBuilder::new(spec, 8.0, 1.0, 0.5, pt(5.0, 5.0), None, 0.0);
        assert_eq!(b.finish().len(), 1);
    }

    #[test]
    fn event_rate_does_not_change_the_line() {
        let run = |hz: f64| {
            let spec = BrushKind::Pen.spec();
            let mut b = StrokeBuilder::new(spec, 5.0, 1.0, 0.5, pt(0.0, 0.0), None, 0.0);
            let n = (hz / 2.0) as i32;
            for i in 1..=n {
                let t = i as f64 / hz;
                let x = (t * 800.0) as f32;
                b.push(pt(x, (x / 60.0).sin() * 50.0), None, t);
            }
            b.points().last().unwrap().p
        };
        assert!(run(125.0).distance(run(1000.0)) < 8.0);
    }
}
