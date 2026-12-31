//! The floating toolbar.

use crate::glass::Glass;
use crate::icons;
use crate::model::{Action, Model, PanelKind, Surface, Tool};
use crate::painter::{bx, Box2, Painter};
use crate::theme::Theme;
use teach_core::color::Color;
use teach_core::geom::{pt, Point};
use teach_core::image::Image;

pub const WIDTH: f32 = 42.0;
const HEAD: f32 = 36.0;
const BUTTON: f32 = 32.0;
const GAP: f32 = 7.0;

/// Groups are separated by a thin line.
const GROUPS: &[&[Action]] = &[
    &[
        Action::Pointer,
        Action::Draw,
        Action::Shapes,
        Action::Text,
        Action::Erase,
        Action::Colors,
    ],
    &[Action::Zoom, Action::Whiteboard, Action::Blackboard],
    &[Action::Undo, Action::Copy, Action::More],
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    /// The top of the toolbar: drag it to move, click it to fold.
    Head,
    Button(Action),
}

fn layout(mut each: impl FnMut(Action, Box2), mut line: impl FnMut(f32)) -> f32 {
    let mut y = HEAD;
    for (i, group) in GROUPS.iter().enumerate() {
        if i > 0 {
            line(y + GAP / 2.0);
            y += GAP;
        }
        for &action in *group {
            each(action, bx((WIDTH - BUTTON) / 2.0, y, BUTTON, BUTTON));
            y += BUTTON;
        }
    }
    y + 5.0
}

pub fn height(m: &Model) -> f32 {
    if m.collapsed {
        WIDTH
    } else {
        layout(|_, _| {}, |_| {})
    }
}

pub fn hit(m: &Model, p: Point) -> Option<Hit> {
    if !bx(0.0, 0.0, WIDTH, height(m)).contains(p) {
        return None;
    }
    let mut found = (m.collapsed || p.y < HEAD).then_some(Hit::Head);
    if found.is_none() {
        layout(
            |a, b| {
                if b.contains(p) {
                    found = Some(Hit::Button(a));
                }
            },
            |_| {},
        );
    }
    found
}

/// Vertical center of a button, where its panel should line up.
pub fn anchor(action: Action) -> f32 {
    let mut y = 0.0;
    layout(
        |a, b| {
            if a == action {
                y = b.center().y;
            }
        },
        |_| {},
    );
    y
}

fn is_on(m: &Model, a: Action) -> bool {
    match a {
        Action::Pointer => m.tool == Tool::Pointer,
        Action::Draw => m.tool == Tool::Draw,
        Action::Shapes => m.tool == Tool::Shape,
        Action::Text => m.tool == Tool::Text,
        Action::Erase => m.tool == Tool::Erase,
        Action::Zoom => m.surface == Surface::Zoom,
        Action::Whiteboard => m.surface == Surface::Whiteboard,
        Action::Blackboard => m.surface == Surface::Blackboard,
        Action::Colors => m.panel == Some(PanelKind::Colors),
        Action::More => m.panel == Some(PanelKind::More),
        _ => false,
    }
}

/// The glass the toolbar is made of.
pub fn glass(light: Option<Point>) -> Glass {
    Glass {
        radius: WIDTH / 2.0,
        tint: 0.42,
        light,
    }
}

pub fn render(m: &Model, hover: Option<Hit>, scale: f32, theme: Theme) -> Image {
    let h = height(m);
    let mut p = Painter::new(WIDTH, h, scale, theme);
    let c = pt(WIDTH / 2.0, WIDTH / 2.0);

    if m.collapsed {
        // Folded: one dot that still tells the tool and the color.
        p.bead(c, 14.0, m.color);
        let tool = match m.tool {
            Tool::Pointer => Action::Pointer,
            Tool::Draw => Action::Draw,
            Tool::Shape => Action::Shapes,
            Tool::Text => Action::Text,
            Tool::Erase => Action::Erase,
        };
        icons::draw(&mut p, tool, c, 17.0, m.color.contrast());
        return p.image;
    }

    let dots = if hover == Some(Hit::Head) {
        theme.ink
    } else {
        theme.faint
    };
    for (x, y) in [(-5.0, -3.0), (0.0, -3.0), (5.0, -3.0)] {
        for dy in [0.0, 5.0] {
            p.disc(pt(c.x + x, c.y + y + dy), 1.3, dots);
        }
    }

    let mut buttons = Vec::new();
    let mut lines = Vec::new();
    layout(|a, b| buttons.push((a, b)), |y| lines.push(y));
    for y in lines {
        p.line(&[pt(12.0, y), pt(WIDTH - 12.0, y)], 1.0, theme.faint);
    }
    for (a, b) in buttons {
        let on = is_on(m, a);
        if on {
            p.gel(b.inset(1.0), 11.0);
        } else if hover == Some(Hit::Button(a)) {
            p.hover(b.inset(1.0), 11.0);
        }
        let ink = match a {
            _ if on => Color::WHITE,
            Action::Undo if !m.can_undo => theme.faint,
            _ => theme.ink,
        };
        match a {
            Action::Colors => {
                p.bead(b.center(), 9.5, m.color);
            }
            Action::Shapes if on => icons::shape(&mut p, m.shape, b.center(), 14.0, ink),
            _ => icons::draw(&mut p, a, b.center(), 19.0, ink),
        }
    }
    p.image
}
