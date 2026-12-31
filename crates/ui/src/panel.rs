//! The panels that open next to the toolbar.
//!
//! A panel is a list of [`Part`]s with a place. Drawing and hit testing both
//! walk that list, so they can never disagree.

use crate::flower::{self, Petal};
use crate::glass::Glass;
use crate::icons;
use crate::model::{Action, Model, PanelKind};
use crate::painter::{bx, Box2, Painter};
use crate::theme::{self, Theme};
use teach_core::brush::BrushKind;
use teach_core::color::Color;
use teach_core::geom::{pt, Point};
use teach_core::image::Image;
use teach_core::raster::Paint;
use teach_core::shapes::ShapeKind;
use teach_core::smoothing::InkPoint;

const PAD: f32 = 12.0;
const WIDTH: f32 = 236.0;
const INNER: f32 = WIDTH - 2.0 * PAD;
const ROW: f32 = 34.0;
const FLOWER: f32 = 102.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    Brush(BrushKind),
    Size(f32),
    Smoothing(f32),
    Shape(ShapeKind),
    Petal(Petal),
    Color(Color),
    /// `None` follows the toolbar.
    Screen(Option<usize>),
    Do(Action),
}

#[derive(Clone, Debug, PartialEq)]
enum Part {
    Title(&'static str),
    Brush(BrushKind),
    Size,
    Smoothing,
    Shape(ShapeKind),
    Flower,
    Vivid,
    Swatch(Color),
    Screen(Option<usize>, String),
    Command(Action),
}

impl Part {
    /// Parts that follow the mouse while it is held.
    fn slides(&self) -> bool {
        matches!(
            self,
            Part::Size | Part::Smoothing | Part::Flower | Part::Vivid
        )
    }
}

/// A panel part held by the mouse.
#[derive(Clone, Debug)]
pub struct Grab(Part, Box2);

struct Flow {
    y: f32,
    parts: Vec<(Part, Box2)>,
}

impl Flow {
    fn row(&mut self, part: Part, h: f32) {
        self.parts.push((part, bx(PAD, self.y, INNER, h)));
        self.y += h;
    }

    fn swatches(&mut self, colors: &[Color], per_row: usize) {
        let step = INNER / per_row as f32;
        for (i, c) in colors.iter().enumerate() {
            let x = PAD + (i % per_row) as f32 * step;
            let y = self.y + (i / per_row) as f32 * step;
            self.parts.push((Part::Swatch(*c), bx(x, y, step, step)));
        }
        self.y += colors.len().div_ceil(per_row) as f32 * step;
    }
}

fn parts(m: &Model, kind: PanelKind) -> (Vec<(Part, Box2)>, f32) {
    let mut f = Flow {
        y: PAD,
        parts: Vec::new(),
    };
    match kind {
        PanelKind::Pens => {
            for b in BrushKind::ALL {
                f.row(Part::Brush(b), ROW);
            }
            f.y += 6.0;
            f.row(Part::Size, 42.0);
            f.row(Part::Smoothing, 42.0);
        }
        PanelKind::Shapes => {
            let cell = INNER / 3.0;
            for (i, s) in ShapeKind::ALL.iter().enumerate() {
                let (col, row) = ((i % 3) as f32, (i / 3) as f32);
                f.parts.push((
                    Part::Shape(*s),
                    bx(PAD + col * cell, f.y + row * 56.0, cell, 56.0),
                ));
            }
            f.y += ShapeKind::ALL.len().div_ceil(3) as f32 * 56.0 + 6.0;
            f.row(Part::Size, 42.0);
        }
        PanelKind::Colors => {
            f.row(Part::Flower, FLOWER * 2.0 + 6.0);
            f.row(Part::Vivid, 40.0);
            f.swatches(&theme::BASICS, 8);
            f.row(Part::Title("Goes well with it"), 24.0);
            f.swatches(&m.petal.companions(), 8);
            if !m.recent.is_empty() {
                f.row(Part::Title("Used in this lesson"), 24.0);
                f.swatches(&m.recent[..m.recent.len().min(8)], 8);
            }
            f.y += 6.0;
            f.row(Part::Command(Action::PickColor), ROW);
        }
        PanelKind::More => {
            for a in [Action::Redo, Action::Save, Action::Clear] {
                f.row(Part::Command(a), ROW);
            }
            f.row(Part::Command(Action::ToggleHidden), ROW);
            if m.screens.len() > 1 {
                f.row(Part::Title("Work on"), 24.0);
                f.row(
                    Part::Screen(None, "The screen with this toolbar".into()),
                    30.0,
                );
                for (i, name) in m.screens.iter().enumerate() {
                    f.row(Part::Screen(Some(i), name.clone()), 30.0);
                }
            }
            f.y += 4.0;
            f.row(Part::Command(Action::Quit), ROW);
        }
    }
    (f.parts, f.y + PAD)
}

/// Width and height in units.
pub fn size(m: &Model, kind: PanelKind) -> Point {
    pt(WIDTH, parts(m, kind).1)
}

/// Mouse button pressed. Keep the returned grab and feed it to [`drag`].
pub fn press(m: &Model, kind: PanelKind, p: Point) -> (Option<Event>, Option<Grab>) {
    let Some((part, b)) = parts(m, kind).0.into_iter().find(|(_, b)| b.contains(p)) else {
        return (None, None);
    };
    if part.slides() {
        let grab = Grab(part, b);
        (drag(m, &grab, p), Some(grab))
    } else {
        (click(&part), None)
    }
}

/// Mouse moved while holding a slider or the flower.
pub fn drag(m: &Model, grab: &Grab, p: Point) -> Option<Event> {
    let Grab(part, b) = grab;
    let t = ((p.x - b.x - 6.0) / (b.w - 12.0)).clamp(0.0, 1.0);
    match part {
        Part::Size => {
            let (lo, hi) = m.brush.spec().sizes;
            // Fine control for thin pens, quick travel for thick ones.
            Some(Event::Size(lo * (hi / lo).powf(t)))
        }
        Part::Smoothing => Some(Event::Smoothing(t)),
        Part::Flower => Some(Event::Petal(flower::at(
            p - b.center(),
            FLOWER,
            m.petal.vivid,
        ))),
        Part::Vivid => Some(Event::Petal(Petal {
            vivid: t,
            ..m.petal
        })),
        _ => None,
    }
}

fn click(part: &Part) -> Option<Event> {
    match part {
        Part::Brush(b) => Some(Event::Brush(*b)),
        Part::Shape(s) => Some(Event::Shape(*s)),
        Part::Swatch(c) => Some(Event::Color(*c)),
        Part::Screen(s, _) => Some(Event::Screen(*s)),
        Part::Command(a) => Some(Event::Do(*a)),
        _ => None,
    }
}

pub fn glass(light: Option<Point>) -> Glass {
    Glass {
        radius: 22.0,
        tint: 0.58,
        light,
    }
}

pub fn render(m: &Model, kind: PanelKind, hover: Option<Point>, scale: f32, theme: Theme) -> Image {
    let (parts, h) = parts(m, kind);
    let mut p = Painter::new(WIDTH, h, scale, theme);
    for (part, b) in &parts {
        let hot = hover.is_some_and(|q| b.contains(q));
        draw(&mut p, m, part, *b, hot);
    }
    p.image
}

fn draw(p: &mut Painter, m: &Model, part: &Part, b: Box2, hot: bool) {
    let mid = b.center();
    let theme = p.theme;
    let back = |p: &mut Painter, on: bool| {
        if on {
            p.gel(b.inset(1.0), 11.0);
        } else if hot {
            p.hover(b.inset(1.0), 11.0);
        }
        if on {
            Color::WHITE
        } else {
            theme.ink
        }
    };
    match part {
        Part::Title(s) => p.text(s, b.x + 2.0, b.y + b.h - 10.0, 11.5, theme.soft),
        Part::Brush(kind) => {
            let ink = back(p, *kind == m.brush);
            p.text(kind.spec().name, b.x + 10.0, mid.y, 13.0, ink);
            let sample = if *kind == m.brush { ink } else { m.color };
            brush_sample(p, *kind, bx(b.x + 104.0, b.y, b.w - 116.0, b.h), sample);
        }
        Part::Shape(kind) => {
            let ink = back(p, *kind == m.shape);
            icons::shape(p, *kind, pt(mid.x, b.y + 21.0), 20.0, ink);
            let w = teach_core::text::measure(kind.name(), 10.5).x;
            p.text(kind.name(), mid.x - w / 2.0, b.y + 45.0, 10.5, ink);
        }
        Part::Size => {
            let (lo, hi) = m.brush.spec().sizes;
            let t = (m.size / lo).ln() / (hi / lo).ln();
            slider(p, b, "Size", &format!("{:.0}", m.size), t, None);
        }
        Part::Smoothing => {
            let v = format!("{:.0}%", m.smoothing * 100.0);
            slider(p, b, "Smooth my drawing", &v, m.smoothing, None);
        }
        Part::Flower => {
            let (vivid, px) = (m.petal.vivid, 1.0 / p.scale);
            p.shade(b, |q| flower::shade(q - mid, FLOWER, vivid, px));
            let at = mid + flower::position(m.petal, FLOWER);
            p.disc(at, 12.0, Color::WHITE);
            p.bead(at, 10.0, m.color);
        }
        Part::Vivid => {
            let t = m.petal.vivid;
            slider(p, b, "Soft", "Vivid", t, Some(m.petal));
        }
        Part::Swatch(c) => {
            let r = b.w / 2.0 - if hot { 1.5 } else { 3.0 };
            p.bead(mid, r, *c);
            if *c == m.color {
                p.ring(mid, r + 2.5, 2.0, theme::GLOW_A);
            }
        }
        Part::Screen(which, name) => {
            back(p, false);
            let on = *which == m.screen;
            let c = pt(b.x + 14.0, mid.y);
            p.ring(c, 6.5, 1.5, if on { theme::GLOW_A } else { theme.soft });
            if on {
                p.disc(c, 3.5, theme::GLOW_A);
            }
            p.text(name, b.x + 30.0, mid.y, 12.5, theme.ink);
        }
        Part::Command(a) => {
            back(p, false);
            let (name, keys) = match a.label().split_once(" (") {
                Some((n, k)) => (n, k.trim_end_matches(')')),
                None => (a.label(), ""),
            };
            // A long name and its keys do not both fit; the hint has the keys.
            let keys = if name.len() > 22 { "" } else { keys };
            icons::draw(p, *a, pt(b.x + 14.0, mid.y), 16.0, theme.ink);
            p.text(name, b.x + 30.0, mid.y, 12.5, theme.ink);
            if *a == Action::ToggleHidden {
                switch(p, pt(b.x + b.w - 19.0, mid.y), m.hidden_from_share);
            } else if !keys.is_empty() {
                let w = teach_core::text::measure(keys, 11.0).x;
                p.text(keys, b.x + b.w - w - 6.0, mid.y, 11.0, theme.soft);
            }
        }
    }
}

const KNOB: Color = teach_core::color::rgb(236, 240, 250);

fn switch(p: &mut Painter, c: Point, on: bool) {
    let track = bx(c.x - 15.0, c.y - 9.0, 30.0, 18.0);
    if on {
        p.gel(track, 9.0);
    } else {
        p.round_rect(track, 9.0, p.theme.faint, 0.6);
    }
    p.bead(pt(c.x + if on { 6.0 } else { -6.0 }, c.y), 7.5, KNOB);
}

/// A small wave drawn with the real pen.
fn brush_sample(p: &mut Painter, kind: BrushKind, b: Box2, color: Color) {
    let spec = kind.spec();
    let r = match kind {
        BrushKind::Pen | BrushKind::Pencil | BrushKind::Neon => 1.6,
        BrushKind::Highlighter => 7.0,
        _ => 4.2,
    };
    let points: Vec<InkPoint> = (0..=40)
        .map(|i| {
            let t = i as f32 / 40.0;
            let ends = (t.min(1.0 - t) * 4.0).min(1.0);
            let k = if spec.taper > 0.0 {
                0.15 + 0.85 * ends
            } else {
                1.0
            };
            InkPoint {
                p: pt(
                    b.x + t * b.w,
                    b.y + b.h / 2.0 + (t * std::f32::consts::TAU).sin() * 5.0,
                ),
                r: r * k,
            }
        })
        .collect();
    p.ink(&points, spec.nib, &Paint::brush(color, &spec));
}

fn slider(p: &mut Painter, b: Box2, left: &str, right: &str, t: f32, tint: Option<Petal>) {
    let theme = p.theme;
    p.text(left, b.x + 2.0, b.y + 11.0, 11.5, theme.soft);
    let w = teach_core::text::measure(right, 11.5).x;
    p.text(right, b.x + b.w - w - 2.0, b.y + 11.0, 11.5, theme.soft);
    let track = bx(b.x + 2.0, b.y + 26.0, b.w - 4.0, 6.0);
    let knob = pt(
        b.x + 6.0 + t.clamp(0.0, 1.0) * (b.w - 12.0),
        track.center().y,
    );
    match tint {
        Some(petal) => {
            p.shade(track, |q| {
                let vivid = ((q.x - track.x) / track.w).clamp(0.0, 1.0);
                let d = crate::painter::round_rect_distance(track, 3.0, q);
                Some((Petal { vivid, ..petal }.color(), 0.5 - d * 2.0))
            });
        }
        None => {
            p.round_rect(track, 3.0, theme.faint, 0.55);
            let done = bx(track.x, track.y, knob.x - track.x, track.h);
            p.gel(done, 3.0);
        }
    }
    p.bead(knob, 8.5, KNOB);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::glass::{compose, Backdrop};
    use crate::model::{Surface, Tool};

    fn model() -> Model {
        let color = teach_core::color::rgb(229, 57, 53);
        let petal = Petal {
            hue: 0.0,
            depth: 0.5,
            vivid: 1.0,
        };
        Model {
            tool: Tool::Draw,
            surface: Surface::Screen,
            panel: None,
            collapsed: false,
            brush: BrushKind::Pen,
            size: 5.0,
            smoothing: 0.5,
            shape: ShapeKind::Arrow,
            color,
            petal: Petal::nearest(color, petal),
            recent: vec![Color::WHITE, color],
            can_undo: true,
            hidden_from_share: true,
            screens: vec!["Screen 1".into(), "Screen 2".into()],
            screen: None,
        }
    }

    #[test]
    fn parts_never_overlap_or_leave_the_panel() {
        let m = model();
        for kind in [
            PanelKind::Pens,
            PanelKind::Shapes,
            PanelKind::Colors,
            PanelKind::More,
        ] {
            let (parts, h) = parts(&m, kind);
            for (i, (_, a)) in parts.iter().enumerate() {
                assert!(a.y + a.h <= h && a.x + a.w <= WIDTH);
                for (_, b) in &parts[i + 1..] {
                    let apart = a.x + a.w <= b.x + 0.01
                        || b.x + b.w <= a.x + 0.01
                        || a.y + a.h <= b.y + 0.01
                        || b.y + b.h <= a.y + 0.01;
                    assert!(apart, "{kind:?}: {a:?} {b:?}");
                }
            }
        }
    }

    #[test]
    fn the_size_slider_covers_the_whole_range() {
        let m = model();
        let (list, _) = parts(&m, PanelKind::Pens);
        let b = list.iter().find(|(p, _)| *p == Part::Size).unwrap().1;
        let y = b.center().y;
        let (left, grab) = press(&m, PanelKind::Pens, pt(b.x + 1.0, y));
        assert_eq!(left, Some(Event::Size(1.0)));
        let right = drag(&m, &grab.unwrap(), pt(999.0, y));
        assert!(matches!(right, Some(Event::Size(s)) if (s - 40.0).abs() < 0.01));
    }

    /// Set `UI_SHEET=/some/folder` to look at the interface without Windows.
    #[test]
    fn renders_everything_on_any_background() {
        let mut m = model();
        for (name, theme) in [("dark", theme::DARK), ("light", theme::LIGHT)] {
            m.collapsed = false;
            let mut out = vec![(
                crate::toolbar::render(&m, None, 1.5, theme),
                crate::toolbar::glass(None),
            )];
            for kind in [
                PanelKind::Pens,
                PanelKind::Colors,
                PanelKind::Shapes,
                PanelKind::More,
            ] {
                out.push((
                    render(&m, kind, None, 1.5, theme),
                    glass(Some(pt(60.0, 40.0))),
                ));
            }
            m.collapsed = true;
            out.push((
                crate::toolbar::render(&m, None, 1.5, theme),
                crate::toolbar::glass(None),
            ));
            let copied = crate::tip::render("Copied", 1.5, true, theme);
            out.push((copied, crate::tip::glass()));

            let mut sheet = lesson(theme.light);
            let mut x = 20;
            for (front, glass) in &out {
                let mut behind = Image::new(front.w, front.h);
                blit(&sheet, &mut behind, x, 20);
                let b = Backdrop::new(behind, 1.5);
                let done = compose(front, Some(&b), *glass, &theme, 1.5);
                assert!(done.data.iter().any(|p| *p != 0));
                for y in 0..done.h {
                    for dx in 0..done.w.min(sheet.w - x) {
                        let s = ((y + 20) * sheet.w + x + dx) as usize;
                        sheet.data[s] = teach_core::raster::over(
                            done.data[(y * done.w + dx) as usize],
                            sheet.data[s],
                        );
                    }
                }
                x += front.w - 14;
            }
            if let Ok(dir) = std::env::var("UI_SHEET") {
                std::fs::write(format!("{dir}/{name}.png"), sheet.to_png()).unwrap();
            }
        }
    }

    fn blit(from: &Image, to: &mut Image, x: i32, y: i32) {
        for ty in 0..to.h {
            for tx in 0..to.w {
                let c = from.color_at(tx + x, ty + y).unwrap_or(Color::BLACK);
                to.data[(ty * to.w + tx) as usize] = c.opaque();
            }
        }
    }

    /// Something to look at through the glass.
    fn lesson(light: bool) -> Image {
        let mut img = Image::new(2000, 790);
        for y in 0..img.h {
            for x in 0..img.w {
                let (u, v) = (x as f32 / 2000.0, y as f32 / 790.0);
                let wave = (u * 9.0 + (v * 5.0).sin()).sin() * 0.5 + 0.5;
                let hue = 3.4 + 2.6 * wave + v;
                let depth = if light {
                    0.12 + 0.2 * wave
                } else {
                    0.55 + 0.3 * v
                };
                let mut c = Petal {
                    hue,
                    depth,
                    vivid: 0.8,
                }
                .color();
                if y % 60 > 44 && (x / 7 * 7919 % 13) < 9 && x % 400 < 330 {
                    c = c.mix(if light { Color::BLACK } else { Color::WHITE }, 0.7);
                }
                img.data[(y * 2000 + x) as usize] = c.opaque();
            }
        }
        img
    }
}
