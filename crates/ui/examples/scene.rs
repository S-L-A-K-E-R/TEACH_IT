//! Draws the interface over a pretend lesson, to judge its size and look
//! without Windows: `cargo run -p teach-ui --example scene -- out_folder`.

use std::rc::Rc;
use teach_core::brush::BrushKind;
use teach_core::canvas::{Background, Canvas};
use teach_core::color::{rgb, Color};
use teach_core::document::{Document, Item};
use teach_core::geom::{pt, Point};
use teach_core::image::Image;
use teach_core::raster::over;
use teach_core::smoothing::InkPoint;
use teach_ui::flower::Petal;
use teach_ui::glass::{self, Backdrop, Glass};
use teach_ui::painter::{bx, Painter};
use teach_ui::{panel, theme, toolbar, Model, PanelKind, Shot, Surface, Tool};

const W: i32 = 1920;
const H: i32 = 1080;

fn main() {
    let dir = std::env::args().nth(1).unwrap_or_else(|| ".".into());
    let mut shots = Vec::new();
    for (name, surface) in [("desktop", Surface::Screen), ("blackboard", Surface::Board)] {
        let (background, doc, color) = match surface {
            Surface::Screen => (Background::Picture(desktop()), notes(), rgb(229, 57, 53)),
            _ => (
                Background::Solid(panel::BLACKBOARD),
                lesson(),
                rgb(253, 216, 53),
            ),
        };
        let mut screen = Image::new(W, H);
        Canvas::new(W, H, background).compose(&doc, &mut screen.data);
        // The two scenes, a few times over, stand for the pictures of a class.
        shots.push(Rc::new(screen.thumbnail(150, 100)));
        let mut m = model(surface, color);
        m.summary.keep_copies = true;
        m.summary.shots = (0..5)
            .map(|i| Shot {
                small: Some(shots[i % shots.len()].clone()),
                kept: i != 2,
            })
            .collect();
        let t = theme::DARK;
        put(
            &mut screen,
            |t| toolbar::render(&m, None, 1.0, t),
            toolbar::glass(None),
            t,
            (4, 230),
        );
        let size = panel::size(&m, PanelKind::Colors);
        let at = (W - size.x as i32 - 46, H - size.y as i32 - 90);
        put(
            &mut screen,
            |t| panel::render(&m, PanelKind::Colors, None, 1.0, t),
            panel::glass(None),
            t,
            at,
        );
        if m.shows(PanelKind::Pens) {
            put(
                &mut screen,
                |t| panel::render(&m, PanelKind::Pens, None, 1.0, t),
                panel::glass(None),
                t,
                (52, 230),
            );
        }
        if m.shows(PanelKind::Summary) {
            put(
                &mut screen,
                |t| panel::render(&m, PanelKind::Summary, None, 1.0, t),
                panel::glass(None),
                t,
                (52, 560),
            );
        }
        std::fs::write(format!("{dir}/{name}.png"), screen.to_png()).expect("writable folder");
    }
}

fn put(
    screen: &mut Image,
    front: impl Fn(theme::Theme) -> Image,
    glass: Glass,
    start: theme::Theme,
    (x, y): (i32, i32),
) {
    let first = front(start);
    let mut behind = Image::new(first.w, first.h);
    for v in 0..first.h {
        for u in 0..first.w {
            let c = screen.color_at(x + u, y + v).unwrap_or(Color::BLACK);
            behind.data[(v * first.w + u) as usize] = c.opaque();
        }
    }
    let backdrop = Backdrop::new(behind, 1.0);
    let theme = backdrop.theme(start);
    let done = glass::compose(&front(theme), Some(&backdrop), glass, &theme, 1.0);
    for v in 0..done.h {
        for u in 0..done.w {
            if x + u < screen.w && y + v < screen.h {
                let s = ((y + v) * screen.w + x + u) as usize;
                screen.data[s] = over(done.data[(v * done.w + u) as usize], screen.data[s]);
            }
        }
    }
}

fn model(surface: Surface, color: Color) -> Model {
    let any = Petal {
        hue: 0.0,
        depth: 0.5,
        vivid: 1.0,
    };
    Model {
        tool: Tool::Draw,
        surface,
        popup: Some(if surface == Surface::Screen {
            PanelKind::Pens
        } else {
            PanelKind::Summary
        }),
        pinned: vec![PanelKind::Colors],
        dark_board: true,
        collapsed: false,
        brush: BrushKind::Pen,
        size: 5.0,
        smoothing: 0.5,
        clean_shapes: true,
        color,
        petal: Petal::nearest(color, any),
        recent: [
            (229, 57, 53),
            (255, 170, 160),
            (150, 24, 24),
            (30, 136, 229),
            (150, 200, 255),
            (10, 40, 120),
            (67, 160, 71),
            (170, 220, 120),
            (253, 216, 53),
            (142, 68, 205),
            (255, 255, 255),
            (90, 90, 90),
        ]
        .map(|(r, g, b)| rgb(r, g, b))
        .to_vec(),
        can_undo: true,
        hidden_from_share: true,
        can_redo: false,
        screens: 2,
        screen: 0,
        summary: Default::default(),
    }
}

fn stroke(brush: BrushKind, color: Color, r: f32, points: Vec<Point>) -> Item {
    Item::Stroke {
        brush,
        color,
        curved: true,
        lines: vec![points.into_iter().map(|p| InkPoint { p, r }).collect()],
    }
}

/// Straight lines, the way the app draws a cleaned-up shape.
fn lines(color: Color, lines: &[&[Point]]) -> Item {
    Item::Stroke {
        brush: BrushKind::Pen,
        color,
        curved: false,
        lines: lines
            .iter()
            .map(|l| l.iter().map(|&p| InkPoint { p, r: 2.5 }).collect())
            .collect(),
    }
}

fn arrow(color: Color, from: Point, tip: Point) -> Item {
    let along = (from - tip) * (26.0 / from.distance(tip));
    let side = pt(-along.y, along.x) * 0.5;
    lines(
        color,
        &[&[from, tip], &[tip + along + side, tip, tip + along - side]],
    )
}

fn ellipse(color: Color, c: Point, half: Point) -> Item {
    let points: Vec<Point> = (0..=100)
        .map(|i| {
            let (s, k) = (i as f32 / 100.0 * std::f32::consts::TAU).sin_cos();
            c + pt(k * half.x, s * half.y)
        })
        .collect();
    lines(color, &[&points])
}

fn text(s: &str, color: Color, size: f32, at: Point) -> Item {
    Item::Text {
        text: s.into(),
        color,
        size,
        at,
    }
}

fn wave(from: Point, w: f32, h: f32, turns: f32) -> Vec<Point> {
    (0..=120)
        .map(|i| {
            let t = i as f32 / 120.0;
            from + pt(t * w, -(t * turns * std::f32::consts::TAU).sin() * h)
        })
        .collect()
}

fn notes() -> Document {
    let red = rgb(229, 57, 53);
    Document::from_items(vec![
        stroke(
            BrushKind::Highlighter,
            rgb(253, 216, 53),
            15.0,
            wave(pt(470.0, 396.0), 420.0, 2.0, 1.0),
        ),
        ellipse(red, pt(562.0, 625.0), pt(130.0, 44.0)),
        arrow(red, pt(1010.0, 500.0), pt(705.0, 608.0)),
        text("start here", red, 36.0, pt(1022.0, 462.0)),
    ])
}

fn lesson() -> Document {
    let (white, yellow) = (rgb(240, 242, 238), rgb(253, 216, 53));
    let blue = rgb(110, 190, 255);
    Document::from_items(vec![
        text("y = sin(x)", white, 64.0, pt(300.0, 140.0)),
        arrow(white, pt(320.0, 850.0), pt(320.0, 330.0)),
        arrow(white, pt(320.0, 850.0), pt(1300.0, 850.0)),
        stroke(
            BrushKind::Neon,
            yellow,
            5.0,
            wave(pt(322.0, 590.0), 900.0, 180.0, 1.5),
        ),
        arrow(blue, pt(760.0, 300.0), pt(500.0, 400.0)),
        text("maximum", blue, 40.0, pt(775.0, 270.0)),
    ])
}

/// A wallpaper and a plain document window.
fn desktop() -> Image {
    let mut p = Painter::new(W as f32 - 28.0, H as f32 - 28.0, 1.0, theme::LIGHT);
    let o = -glass::MARGIN;
    p.shade(bx(o, o, W as f32, H as f32), |q| {
        let (u, v) = (q.x / W as f32, q.y / H as f32);
        let t = ((u * 3.0 + (v * 2.6).sin()).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
        let c = rgb(24, 60, 140).mix(rgb(96, 190, 226), t);
        Some((c.mix(rgb(230, 120, 190), 0.55 * (v * t)), 1.0))
    });
    p.round_rect(bx(320.0, 110.0, 1130.0, 850.0), 10.0, Color::WHITE, 1.0);
    p.round_rect(
        bx(320.0, 110.0, 1130.0, 46.0),
        10.0,
        rgb(232, 236, 244),
        1.0,
    );
    let ink = rgb(40, 44, 56);
    p.text("Lesson 4", 344.0, 133.0, 16.0, ink);
    p.text("Functions and graphs", 450.0, 240.0, 40.0, ink);
    for (i, line) in [
        "A function links each number to exactly one other number.",
        "We can draw it, point by point.",
        "Exercise 1: find where the curve crosses the axis.",
        "",
        "",
        "f(x) = 2x + 1",
        "",
        "Exercise 2: draw the graph of the function above.",
        "Which numbers give a negative result?",
    ]
    .iter()
    .enumerate()
    {
        p.text(line, 470.0, 320.0 + i as f32 * 58.0, 24.0, ink);
    }
    p.shade(bx(o, H as f32 - 48.0 + o, W as f32, 48.0), |_| {
        Some((rgb(236, 240, 248), 0.9))
    });
    for i in 0..7 {
        let b = bx(780.0 + i as f32 * 50.0, H as f32 - 40.0 + o, 32.0, 32.0);
        let hue = i as f32 * 0.9;
        let c = Petal {
            hue,
            depth: 0.45,
            vivid: 0.9,
        };
        p.round_rect(b, 8.0, c.color(), 1.0);
    }
    p.image
}
