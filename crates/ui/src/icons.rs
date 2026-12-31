//! Icons, drawn as lines on a 24x24 grid so they stay sharp at every size.

use crate::model::Action;
use crate::painter::{bx, Painter};
use teach_core::color::Color;
use teach_core::geom::{pt, Point};
use teach_core::shapes::ShapeKind;

const W: f32 = 1.8;

/// Draws an icon centered on `c`, `size` units wide.
pub fn draw(p: &mut Painter, action: Action, c: Point, size: f32, color: Color) {
    let k = size / 24.0;
    let at = |x: f32, y: f32| pt(c.x + (x - 12.0) * k, c.y + (y - 12.0) * k);
    let mut path = |points: &[(f32, f32)]| {
        let pts: Vec<Point> = points.iter().map(|&(x, y)| at(x, y)).collect();
        p.line(&pts, W * k, color);
    };
    match action {
        Action::Pointer => path(&[
            (6.0, 3.5),
            (6.0, 18.5),
            (10.0, 14.8),
            (12.8, 20.5),
            (15.2, 19.3),
            (12.6, 13.8),
            (18.0, 13.5),
            (6.0, 3.5),
        ]),
        Action::Draw => {
            path(&[
                (4.5, 19.5),
                (5.8, 14.6),
                (16.0, 4.4),
                (19.6, 8.0),
                (9.4, 18.2),
                (4.5, 19.5),
            ]);
            path(&[(13.4, 7.0), (17.0, 10.6)]);
        }
        Action::Shapes => {
            path(&[
                (3.5, 10.5),
                (3.5, 3.5),
                (10.5, 3.5),
                (10.5, 10.5),
                (3.5, 10.5),
            ]);
            path(&[(5.0, 20.5), (9.0, 13.5), (13.0, 20.5), (5.0, 20.5)]);
            p.ring(at(16.8, 10.5), 4.6 * k, W * k, color);
        }
        Action::Text => {
            path(&[(5.0, 7.5), (5.0, 4.5), (19.0, 4.5), (19.0, 7.5)]);
            path(&[(12.0, 4.5), (12.0, 19.5)]);
            path(&[(9.0, 19.5), (15.0, 19.5)]);
        }
        Action::Erase => {
            path(&[
                (9.0, 19.5),
                (4.0, 14.5),
                (14.0, 4.5),
                (20.0, 10.5),
                (11.0, 19.5),
                (9.0, 19.5),
            ]);
            path(&[(9.0, 9.5), (15.0, 15.5)]);
            path(&[(11.0, 19.5), (20.0, 19.5)]);
        }
        Action::PickColor => {
            path(&[
                (4.0, 20.0),
                (4.8, 16.2),
                (12.5, 8.5),
                (15.5, 11.5),
                (7.8, 19.2),
                (4.0, 20.0),
            ]);
            path(&[(10.8, 6.8), (17.2, 13.2)]);
            path(&[(14.2, 9.8), (18.2, 5.8)]);
            path(&[(17.2, 4.8), (19.2, 6.8)]);
        }
        Action::Zoom => {
            path(&[(15.2, 15.2), (20.5, 20.5)]);
            path(&[(7.6, 10.2), (12.8, 10.2)]);
            path(&[(10.2, 7.6), (10.2, 12.8)]);
            p.ring(at(10.2, 10.2), 7.6 * k, W * k, color);
        }
        Action::Whiteboard | Action::Blackboard => {
            path(&[(8.0, 20.5), (10.0, 16.5)]);
            path(&[(16.0, 20.5), (14.0, 16.5)]);
            let board = bx(at(3.0, 4.0).x, at(3.0, 4.0).y, 18.0 * k, 12.5 * k);
            if action == Action::Whiteboard {
                p.round_rect(board, 2.0 * k, color, 1.0);
            } else {
                p.round_border(board, 2.0 * k, W * k, color);
            }
        }
        Action::Undo | Action::Redo => {
            let flip = |x: f32| {
                if action == Action::Undo {
                    x
                } else {
                    24.0 - x
                }
            };
            path(&[(flip(8.0), 4.5), (flip(4.0), 8.5), (flip(8.0), 12.5)]);
            path(&[
                (flip(4.0), 8.5),
                (flip(14.0), 8.5),
                (flip(17.5), 9.6),
                (flip(19.6), 12.0),
                (flip(20.0), 14.5),
                (flip(19.0), 17.2),
                (flip(16.5), 19.0),
                (flip(14.0), 19.5),
                (flip(9.0), 19.5),
            ]);
        }
        Action::Copy => {
            path(&[
                (15.5, 5.0),
                (15.5, 3.5),
                (4.0, 3.5),
                (4.0, 15.5),
                (5.5, 15.5),
            ]);
            let b = at(8.0, 8.0);
            p.round_border(bx(b.x, b.y, 12.5 * k, 12.5 * k), 2.0 * k, W * k, color);
        }
        Action::Save => {
            path(&[(12.0, 3.5), (12.0, 15.0)]);
            path(&[(7.5, 10.5), (12.0, 15.0), (16.5, 10.5)]);
            path(&[(4.0, 16.0), (4.0, 20.0), (20.0, 20.0), (20.0, 16.0)]);
        }
        Action::Clear => {
            path(&[(4.0, 6.5), (20.0, 6.5)]);
            path(&[(9.0, 6.0), (9.0, 3.5), (15.0, 3.5), (15.0, 6.0)]);
            path(&[(6.0, 7.0), (7.0, 20.5), (17.0, 20.5), (18.0, 7.0)]);
        }
        Action::ToggleHidden => {
            path(&[
                (3.0, 12.0),
                (7.0, 7.6),
                (12.0, 6.0),
                (17.0, 7.6),
                (21.0, 12.0),
                (17.0, 16.4),
                (12.0, 18.0),
                (7.0, 16.4),
                (3.0, 12.0),
            ]);
            p.disc(at(12.0, 12.0), 2.6 * k, color);
        }
        Action::More => {
            for x in [6.0, 12.0, 18.0] {
                p.disc(at(x, 12.0), 1.7 * k, color);
            }
        }
        Action::Quit => {
            path(&[(6.0, 6.0), (18.0, 18.0)]);
            path(&[(18.0, 6.0), (6.0, 18.0)]);
        }
        // Shown as the current color instead of an icon.
        Action::Colors => p.disc(c, 7.0 * k, color),
    }
}

/// Draws a small picture of a shape inside a box.
pub fn shape(p: &mut Painter, kind: ShapeKind, c: Point, size: f32, color: Color) {
    let h = size / 2.0;
    let flat = if kind == ShapeKind::Rectangle {
        0.72
    } else {
        1.0
    };
    let (a, b) = match kind {
        ShapeKind::Line | ShapeKind::Arrow | ShapeKind::DoubleArrow => {
            (c + pt(-h, h), c + pt(h, -h))
        }
        _ => (c + pt(-h, -h * flat), c + pt(h, h * flat)),
    };
    for line in kind.outline(a, b, 0.0) {
        p.line(&line, 1.7, color);
    }
}
