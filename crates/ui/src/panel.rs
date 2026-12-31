//! The panels that open next to the toolbar.
//!
//! A panel is a list of [`Part`]s with a place. Drawing and hit testing both
//! walk that list, so they can never disagree.

use crate::flower::{self, Petal};
use crate::glass::Glass;
use crate::icons;
use crate::model::{Action, Format, Model, PanelKind, Summary};
use crate::painter::{bx, gloss, round_rect_distance, Box2, Painter};
use crate::theme::{self, Theme};
use teach_core::brush::BrushKind;
use teach_core::color::Color;
use teach_core::geom::{pt, Point};
use teach_core::image::Image;
use teach_core::raster::Paint;
use teach_core::smoothing::InkPoint;

const PAD: f32 = 12.0;
const ROW: f32 = 34.0;
/// Dark board: slate green, easier on the eyes than pure black.
pub const BLACKBOARD: Color = teach_core::color::rgb(24, 33, 30);

const RIBBON: f32 = 28.0;
const CORNER: f32 = 26.0;
const FLOWER: f32 = 80.0;

fn width(kind: PanelKind) -> f32 {
    match kind {
        PanelKind::Colors => 188.0,
        PanelKind::Board => 200.0,
        _ => 236.0,
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    Brush(BrushKind),
    Size(f32),
    Smoothing(f32),
    CleanShapes,
    /// The board becomes dark (true) or light.
    Board(bool),
    Petal(Petal),
    Color(Color),
    Do(Action),
    /// Leaves a picture out of the class summary, or takes it back.
    Shot(usize),
    /// Another page of pictures.
    Page(usize),
    KeepCopies,
    Export(Format),
    OpenFolder,
    NewClass,
    LastClass,
    Close,
}

#[derive(Clone, Debug, PartialEq)]
enum Part {
    Title(&'static str),
    Brush(BrushKind),
    Size,
    Smoothing,
    CleanShapes,
    Flower,
    /// Colors side by side in one ribbon of glass.
    Ribbon(Vec<Color>),
    Board(bool),
    CloseBoard,
    /// How many pictures the class has.
    Count,
    Shot(usize),
    /// Previous or next page of pictures.
    Turn(usize, bool),
    KeepCopies,
    Export(Format),
    /// A line of text that does something.
    Row(&'static str, Event),
    /// Small buttons in the empty corners.
    Dropper,
    Close,
}

impl Part {
    /// Parts that follow the mouse while it is held.
    fn slides(&self) -> bool {
        matches!(self, Part::Size | Part::Smoothing | Part::Flower)
    }
}

/// A panel part held by the mouse.
#[derive(Clone, Debug)]
pub struct Grab(Part, Box2);

struct Flow {
    w: f32,
    y: f32,
    parts: Vec<(Part, Box2)>,
}

impl Flow {
    fn row(&mut self, part: Part, h: f32) {
        self.parts
            .push((part, bx(PAD, self.y, self.w - 2.0 * PAD, h)));
        self.y += h;
    }

    /// One short ribbon per color family, as many on a row as fit.
    fn clusters(&mut self, families: &[Vec<Color>]) {
        let (gap, room) = (7.0, self.w - 2.0 * PAD);
        // Seven colors, the largest family, fill a row.
        let step = room / FAMILY_SIZE as f32;
        let mut x = 0.0;
        for colors in families {
            let w = step * colors.len() as f32;
            if x > 0.0 && x + w > room + 0.1 {
                x = 0.0;
                self.y += RIBBON;
            }
            self.parts
                .push((Part::Ribbon(colors.clone()), bx(PAD + x, self.y, w, RIBBON)));
            x += w + gap;
        }
        self.y += RIBBON;
    }
}

const FAMILY_SIZE: usize = 7;

/// Sorts colors into families (reds, blues, greys...), each from light to
/// dark. Families follow the rainbow; `colors` has the newest first.
fn families(colors: &[Color]) -> Vec<Vec<Color>> {
    // Where a family ends, in degrees of perceptual hue. The last one, pink,
    // continues to the start of red.
    const ENDS: [f32; 8] = [48.0, 80.0, 118.0, 168.0, 222.0, 282.0, 326.0, 370.0];
    const GREY: usize = ENDS.len();
    let mut out = vec![Vec::new(); ENDS.len() + 1];
    for c in colors {
        let o = c.to_oklch();
        let mut hue = o.h.to_degrees();
        if hue < 10.0 {
            hue += 360.0;
        }
        let family = if o.c < 0.03 {
            GREY
        } else {
            ENDS.iter().position(|end| hue < *end).unwrap_or(0)
        };
        if out[family].len() < FAMILY_SIZE {
            out[family].push(*c);
        }
    }
    for f in &mut out {
        f.sort_by(|a: &Color, b| b.to_oklch().l.total_cmp(&a.to_oklch().l));
    }
    out.retain(|f| !f.is_empty());
    out
}

fn parts(m: &Model, kind: PanelKind) -> (Vec<(Part, Box2)>, f32) {
    let w = width(kind);
    let mut f = Flow {
        w,
        y: PAD,
        parts: Vec::new(),
    };
    let corner = |y: f32| bx(w - CORNER - 7.0, y, CORNER, CORNER);
    if m.pinned.contains(&kind) {
        f.parts.push((Part::Close, corner(7.0)));
        if !matches!(kind, PanelKind::Colors | PanelKind::Summary) {
            f.row(Part::Title(title(kind)), 26.0);
            f.parts[1].1.w -= CORNER;
            f.y += 2.0;
        }
    }
    match kind {
        PanelKind::Pens => {
            for b in BrushKind::ALL {
                f.row(Part::Brush(b), ROW);
            }
            f.y += 6.0;
            f.row(Part::Size, 42.0);
            f.row(Part::Smoothing, 42.0);
            f.row(Part::CleanShapes, ROW);
        }
        PanelKind::Board => {
            let half = (w - 2.0 * PAD) / 2.0;
            for (i, dark) in [true, false].into_iter().enumerate() {
                let b = bx(PAD + i as f32 * half, f.y, half, 84.0);
                f.parts.push((Part::Board(dark), b));
            }
            f.y += 88.0;
            f.row(Part::CloseBoard, 30.0);
        }
        PanelKind::Summary => summary(&mut f, &m.summary),
        PanelKind::Colors => {
            f.parts
                .push((Part::Dropper, corner(PAD + FLOWER * 2.0 - CORNER + 10.0)));
            f.row(Part::Flower, FLOWER * 2.0 + 4.0);
            f.y += 8.0;
            f.row(Part::Ribbon(theme::BASICS.to_vec()), RIBBON);
            f.row(Part::Title("Softer versions"), 19.0);
            f.row(Part::Ribbon(m.petal.softer().to_vec()), RIBBON);
            f.row(Part::Title("Goes well with it"), 19.0);
            f.row(Part::Ribbon(m.petal.companions().to_vec()), RIBBON);
            if !m.recent.is_empty() {
                f.row(Part::Title("My colors"), 24.0);
                f.clusters(&families(&m.recent));
            }
        }
    }
    (f.parts, f.y + PAD)
}

const SHOT: f32 = 48.0;

fn summary(f: &mut Flow, s: &Summary) {
    let room = f.w - 2.0 * PAD;
    f.row(Part::Count, 24.0);
    // The corner belongs to the button that closes a kept panel.
    if let Some(count) = f.parts.last_mut() {
        count.1.w -= CORNER;
    }
    if s.shots.is_empty() {
        f.row(Part::Title("What you copy or keep appears here."), 24.0);
    } else {
        let third = room / 3.0;
        for (n, i) in s.visible().enumerate() {
            let (x, y) = ((n % 3) as f32, (n / 3) as f32);
            let b = bx(PAD + x * third, f.y + y * SHOT, third, SHOT);
            f.parts.push((Part::Shot(i), b));
        }
        f.y += SHOT * s.visible().len().div_ceil(3) as f32 + 2.0;
        let pages = s.pages();
        let mut hint = bx(PAD, f.y, room, 24.0);
        if pages > 1 {
            hint.w -= 56.0;
            for (x, next) in [(room - 56.0, false), (room - 28.0, true)] {
                let to = if next { s.page + 1 } else { s.page + pages - 1 } % pages;
                f.parts
                    .push((Part::Turn(to, next), bx(PAD + x, f.y, 28.0, 24.0)));
            }
        }
        f.parts
            .push((Part::Title("Click one to leave it out"), hint));
        f.y += 28.0;
        for (i, format) in [Format::Pdf, Format::WebP, Format::Png]
            .into_iter()
            .enumerate()
        {
            let b = bx(PAD + i as f32 * third, f.y, third, 32.0);
            f.parts.push((Part::Export(format), b));
        }
        f.y += 36.0;
    }
    f.row(Part::KeepCopies, ROW);
    if s.can_go_back {
        f.row(
            Part::Row("Back to the class before", Event::LastClass),
            30.0,
        );
    } else if !s.shots.is_empty() {
        f.row(Part::Row("Open the folder", Event::OpenFolder), 30.0);
        f.row(Part::Row("Start a new class", Event::NewClass), 30.0);
    }
}

/// Width and height in units.
pub fn size(m: &Model, kind: PanelKind) -> Point {
    pt(width(kind), parts(m, kind).1)
}

fn title(kind: PanelKind) -> &'static str {
    match kind {
        PanelKind::Pens => "Pens",
        PanelKind::Colors => "Colors",
        PanelKind::Board => "Board",
        PanelKind::Summary => "Class summary",
    }
}

fn part_at(m: &Model, kind: PanelKind, p: Point) -> Option<(Part, Box2)> {
    parts(m, kind).0.into_iter().find(|(part, b)| {
        let round = *part != Part::Flower || p.distance(b.center()) < FLOWER + 3.0;
        b.contains(p) && round && !matches!(part, Part::Title(_) | Part::Count)
    })
}

/// Mouse button pressed. Nothing at all means the panel itself was grabbed,
/// to be moved around. Keep the returned grab and feed it to [`drag`].
pub fn press(m: &Model, kind: PanelKind, p: Point) -> (Option<Event>, Option<Grab>) {
    let Some((part, b)) = part_at(m, kind, p) else {
        return (None, None);
    };
    if part.slides() {
        let grab = Grab(part, b);
        (drag(m, &grab, p), Some(grab))
    } else {
        (click(&part, p.x - b.x, b.w), None)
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
        Part::Flower => Some(Event::Petal(flower::at(p - b.center(), FLOWER))),
        _ => None,
    }
}

fn click(part: &Part, x: f32, w: f32) -> Option<Event> {
    match part {
        Part::Brush(b) => Some(Event::Brush(*b)),
        Part::Board(dark) => Some(Event::Board(*dark)),
        Part::CloseBoard => Some(Event::Do(Action::Pointer)),
        Part::CleanShapes => Some(Event::CleanShapes),
        Part::Ribbon(colors) => {
            let i = (x / w * colors.len() as f32) as usize;
            colors.get(i).copied().map(Event::Color)
        }
        Part::Shot(i) => Some(Event::Shot(*i)),
        Part::Turn(page, _) => Some(Event::Page(*page)),
        Part::KeepCopies => Some(Event::KeepCopies),
        Part::Export(format) => Some(Event::Export(*format)),
        Part::Row(_, event) => Some(*event),
        Part::Dropper => Some(Event::Do(Action::PickColor)),
        Part::Close => Some(Event::Close),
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
    let mut p = Painter::new(width(kind), h, scale, theme);
    let hot = hover.and_then(|q| part_at(m, kind, q));
    for (part, b) in &parts {
        let hot = hot.as_ref().is_some_and(|(_, h)| h == b);
        draw(&mut p, m, part, *b, hover.filter(|_| hot));
    }
    p.image
}

fn draw(p: &mut Painter, m: &Model, part: &Part, b: Box2, hover: Option<Point>) {
    let hot = hover.is_some();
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
        Part::Board(dark) => {
            let ink = back(p, *dark == m.dark_board);
            let sheet = bx(b.x + 10.0, b.y + 9.0, b.w - 20.0, 46.0);
            let (paper, chalk, name) = if *dark {
                (BLACKBOARD, Color::WHITE, "Dark")
            } else {
                (Color::WHITE, theme::LIGHT.ink, "Light")
            };
            p.round_rect(sheet, 7.0, paper, 1.0);
            p.round_border(sheet, 7.0, 1.0, theme.faint);
            brush_sample(p, BrushKind::Pen, sheet.inset(12.0), chalk);
            let w = teach_core::text::measure(name, 12.5).x;
            p.text(name, mid.x - w / 2.0, b.y + 69.0, 12.5, ink);
        }
        Part::CloseBoard => {
            back(p, false);
            let name = "Back to my screen";
            let w = teach_core::text::measure(name, 12.5).x;
            p.text(name, mid.x - w / 2.0, mid.y, 12.5, theme.ink);
        }
        Part::Count => {
            let all = m.summary.shots.len();
            let kept = m.summary.shots.iter().filter(|s| s.kept).count();
            let s = match (all, all - kept) {
                (0, _) => title(PanelKind::Summary).to_string(),
                (1, 0) => "Class summary: 1 picture".to_string(),
                (_, 0) => format!("Class summary: {all} pictures"),
                _ => format!("Class summary: {kept} of {all} pictures"),
            };
            p.text(&s, b.x + 2.0, mid.y - 1.0, 12.5, theme.ink);
        }
        Part::Shot(i) => shot(p, &m.summary.shots[*i], b.inset(2.5), hot),
        Part::Turn(_, next) => {
            back(p, false);
            let d = if *next { 3.0 } else { -3.0 };
            let tip = mid + pt(d, 0.0);
            let arrow = [mid + pt(-d, -5.0), tip, mid + pt(-d, 5.0)];
            p.line(&arrow, 1.8, theme.ink);
        }
        Part::Export(format) => {
            // The PDF is what most classes need, so it stands out.
            let ink = back(p, *format == Format::Pdf);
            if *format != Format::Pdf {
                p.round_border(b.inset(1.5), 10.5, 1.0, theme.faint);
            }
            let name = match format {
                Format::Pdf => "One PDF",
                Format::WebP => "WebP",
                Format::Png => "PNG",
            };
            let w = teach_core::text::measure(name, 12.5).x;
            p.text(name, mid.x - w / 2.0, mid.y, 12.5, ink);
        }
        Part::Row(name, _) => {
            back(p, false);
            p.text(name, b.x + 2.0, mid.y, 12.5, theme.ink);
        }
        Part::KeepCopies => {
            back(p, false);
            p.text("Also keep what I copy", b.x + 2.0, mid.y, 12.5, theme.ink);
            switch(p, pt(b.x + b.w - 19.0, mid.y), m.summary.keep_copies);
        }
        Part::CleanShapes => {
            back(p, false);
            p.text("Make my shapes perfect", b.x + 2.0, mid.y, 12.5, theme.ink);
            switch(p, pt(b.x + b.w - 19.0, mid.y), m.clean_shapes);
        }
        Part::Size => {
            let (lo, hi) = m.brush.spec().sizes;
            let t = (m.size / lo).ln() / (hi / lo).ln();
            slider(p, b, "Size", &format!("{:.0}", m.size), t);
        }
        Part::Smoothing => {
            let v = format!("{:.0}%", m.smoothing * 100.0);
            slider(p, b, "Smooth my drawing", &v, m.smoothing);
        }
        Part::Flower => {
            let px = 1.0 / p.scale;
            p.shade(b, |q| flower::shade(q - mid, FLOWER, px));
            let at = mid + flower::position(m.petal, FLOWER);
            p.chip(bx(at.x - 11.0, at.y - 11.0, 22.0, 22.0), m.color);
        }
        Part::Dropper | Part::Close => {
            if hot {
                p.hover(b, 9.0);
            }
            let (icon, size, ink) = match part {
                Part::Dropper => (Action::PickColor, 18.0, theme.ink),
                _ => (Action::Quit, 13.0, theme.soft),
            };
            icons::draw(p, icon, mid, size, ink);
        }
        Part::Ribbon(colors) => ribbon(p, b, colors, m.color, hover),
    }
}

/// One bar of glass poured in several colors that melt into each other. The
/// current color rises out of it as a chip; the one under the pointer swells.
fn ribbon(p: &mut Painter, b: Box2, colors: &[Color], current: Color, hover: Option<Point>) {
    let bar = bx(b.x, b.y + 5.0, b.w, b.h - 10.0);
    let step = bar.w / colors.len() as f32;
    let px = 1.0 / p.scale;
    let pick = |x: f32| colors[((x / step).max(0.0) as usize).min(colors.len() - 1)];
    p.shade(bar, |q| {
        // Neighbors blend over a few units instead of meeting at a hard line.
        let x = q.x - bar.x;
        let edge = (x / step).round() * step;
        let t = ((x - edge) / 5.0 + 0.5).clamp(0.0, 1.0);
        let t = t * t * (3.0 - 2.0 * t);
        let c = pick(edge - step / 2.0).mix(pick(edge + step / 2.0), t);
        Some(gloss(c, q, bar, 10.0, px))
    });
    let part = |i: usize| bx(bar.x + i as f32 * step, bar.y, step, bar.h);
    if let Some(i) = hover.map(|q| ((q.x - bar.x) / step) as usize) {
        if let Some(c) = colors.get(i) {
            let r = part(i).inset(-2.0);
            p.shade(r, |q| Some(gloss(*c, q, r, 9.0, px)));
        }
    }
    if let Some(i) = colors.iter().position(|c| *c == current) {
        let r = part(i);
        let w = r.w.min(38.0);
        let x = (r.center().x - w / 2.0).clamp(b.x, b.x + b.w - w);
        p.chip(bx(x, b.y + 1.0, w, b.h - 2.0), current);
    }
}

/// A picture of the class. Left out, it fades behind a cross.
fn shot(p: &mut Painter, shot: &crate::model::Shot, b: Box2, hot: bool) {
    let px = 1.0 / p.scale;
    let theme = p.theme;
    p.round_rect(b, 6.0, theme.faint, 0.5);
    if let Some(image) = &shot.small {
        // Fills the frame; what sticks out on one side is cut.
        let k = (image.w as f32 / b.w).min(image.h as f32 / b.h);
        let half = pt(image.w as f32, image.h as f32) * 0.5;
        let strength = if shot.kept { 1.0 } else { 0.25 };
        p.shade(b, |q| {
            let at = half + (q - b.center()) * k;
            let c = image.color_at(at.x as i32, at.y as i32)?;
            let d = round_rect_distance(b, 6.0, q);
            Some((c, (0.5 - d / px).clamp(0.0, 1.0) * strength))
        });
    }
    let rim = if hot { theme.ink } else { theme.soft };
    p.round_border(b, 6.0, if hot { 1.8 } else { 1.0 }, rim);
    if !shot.kept || hot {
        // Shows what a click does, or did.
        let c = pt(b.x + b.w - 9.0, b.y + 9.0);
        p.disc(c, 7.0, Color::BLACK);
        let d = 2.6;
        if shot.kept || !hot {
            p.line(&[c + pt(-d, -d), c + pt(d, d)], 1.5, Color::WHITE);
            p.line(&[c + pt(d, -d), c + pt(-d, d)], 1.5, Color::WHITE);
        } else {
            p.line(&[c + pt(-d, 0.0), c + pt(d, 0.0)], 1.5, Color::WHITE);
            p.line(&[c + pt(0.0, -d), c + pt(0.0, d)], 1.5, Color::WHITE);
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
        BrushKind::Pen => 1.8,
        BrushKind::Brush => 4.5,
        BrushKind::Highlighter => 7.0,
        BrushKind::Neon => 1.8,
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
    p.ink(&points, spec.nib, &Paint::pen(color, &spec));
}

fn slider(p: &mut Painter, b: Box2, left: &str, right: &str, t: f32) {
    let theme = p.theme;
    p.text(left, b.x + 2.0, b.y + 11.0, 11.5, theme.soft);
    let w = teach_core::text::measure(right, 11.5).x;
    p.text(right, b.x + b.w - w - 2.0, b.y + 11.0, 11.5, theme.soft);
    let track = bx(b.x + 2.0, b.y + 26.0, b.w - 4.0, 6.0);
    let knob = pt(
        b.x + 6.0 + t.clamp(0.0, 1.0) * (b.w - 12.0),
        track.center().y,
    );
    p.round_rect(track, 3.0, theme.faint, 0.55);
    let done = bx(track.x, track.y, knob.x - track.x, track.h);
    p.gel(done, 3.0);
    p.bead(knob, 8.5, KNOB);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::glass::{compose, Backdrop};
    use crate::model::{Shot, Surface, Tool};
    use std::rc::Rc;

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
            popup: None,
            pinned: vec![PanelKind::Colors],
            dark_board: true,
            collapsed: false,
            brush: BrushKind::Pen,
            size: 5.0,
            smoothing: 0.5,
            clean_shapes: true,
            color,
            petal: Petal::nearest(color, petal),
            recent: [
                (229, 57, 53),
                (255, 170, 160),
                (120, 20, 20),
                (30, 136, 229),
                (150, 200, 255),
                (10, 40, 120),
                (255, 255, 255),
                (90, 90, 90),
                (67, 160, 71),
                (253, 216, 53),
            ]
            .map(|(r, g, b)| teach_core::color::rgb(r, g, b))
            .to_vec(),
            can_undo: true,
            hidden_from_share: true,
            can_redo: false,
            screens: 2,
            screen: 0,
            summary: Summary {
                shots: (0..11)
                    .map(|i| Shot {
                        small: Some(Rc::new(lesson(i % 2 == 0).thumbnail(140, 90))),
                        kept: i != 4,
                    })
                    .collect(),
                keep_copies: true,
                ..Summary::default()
            },
        }
    }

    #[test]
    fn parts_never_overlap_or_leave_the_panel() {
        let m = model();
        for kind in PanelKind::ALL {
            let (parts, h) = parts(&m, kind);
            // Buttons may use the corners the flower leaves empty.
            let parts: Vec<_> = parts.iter().filter(|p| p.0 != Part::Flower).collect();
            for (i, (_, a)) in parts.iter().enumerate() {
                assert!(a.y + a.h <= h && a.x + a.w <= width(kind));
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
    fn close_reds_stay_together_and_apart_from_blues() {
        let f = families(&model().recent);
        assert_eq!(f[0].len(), 3, "light, plain and dark red");
        assert_eq!(f[0][0], teach_core::color::rgb(255, 170, 160));
        assert_eq!(f.iter().map(Vec::len).collect::<Vec<_>>(), [3, 1, 1, 3, 2]);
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
        assert!(matches!(right, Some(Event::Size(s)) if (s - 60.0).abs() < 0.01));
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
            for kind in PanelKind::ALL {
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
        let mut img = Image::new(1500, 900);
        for y in 0..img.h {
            for x in 0..img.w {
                let (u, v) = (x as f32 / 1500.0, y as f32 / 900.0);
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
                img.data[(y * 1500 + x) as usize] = c.opaque();
            }
        }
        img
    }
}
