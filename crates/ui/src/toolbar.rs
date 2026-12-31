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
const HEAD: f32 = 30.0;
const BUTTON: f32 = 28.0;
const GAP: f32 = 7.0;

/// Groups are separated by a thin line.
const GROUPS: &[&[Action]] = &[
    &[
        Action::Pointer,
        Action::Draw,
        Action::Text,
        Action::Erase,
        Action::Colors,
    ],
    &[Action::Zoom, Action::Whiteboard, Action::Blackboard],
    &[Action::Undo, Action::Redo, Action::Clear],
    &[Action::Copy, Action::Save],
    &[Action::ToggleHidden, Action::NextScreen, Action::Quit],
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    /// The top of the toolbar: drag it to move, click it to fold.
    Head,
    Button(Action),
}

fn layout(m: &Model, mut each: impl FnMut(Action, Box2), mut line: impl FnMut(f32)) -> f32 {
    let mut y = HEAD;
    for (i, group) in GROUPS.iter().enumerate() {
        if i > 0 {
            line(y + GAP / 2.0);
            y += GAP;
        }
        for &action in *group {
            if action == Action::NextScreen && m.screens < 2 {
                continue;
            }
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
        layout(m, |_, _| {}, |_| {})
    }
}

pub fn hit(m: &Model, p: Point) -> Option<Hit> {
    if !bx(0.0, 0.0, WIDTH, height(m)).contains(p) {
        return None;
    }
    let mut found = (m.collapsed || p.y < HEAD).then_some(Hit::Head);
    if found.is_none() {
        layout(
            m,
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
pub fn anchor(m: &Model, action: Action) -> f32 {
    let mut y = 0.0;
    layout(
        m,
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
        Action::Text => m.tool == Tool::Text,
        Action::Erase => m.tool == Tool::Erase,
        Action::Zoom => m.surface == Surface::Zoom,
        Action::Whiteboard => m.surface == Surface::Whiteboard,
        Action::Blackboard => m.surface == Surface::Blackboard,
        Action::Colors => m.shows(PanelKind::Colors),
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
    let c = pt(
        WIDTH / 2.0,
        if m.collapsed { WIDTH } else { HEAD + 4.0 } / 2.0,
    );

    if m.collapsed {
        // Folded: one dot that still tells the tool and the color.
        p.bead(c, 14.0, m.color);
        let tool = match m.tool {
            Tool::Pointer => Action::Pointer,
            Tool::Draw => Action::Draw,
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
    layout(m, |a, b| buttons.push((a, b)), |y| lines.push(y));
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
            Action::Redo if !m.can_redo => theme.faint,
            _ => theme.ink,
        };
        match a {
            Action::Colors => {
                let c = b.center();
                p.chip(bx(c.x - 10.0, c.y - 10.0, 20.0, 20.0), m.color);
            }
            Action::NextScreen => {
                icons::draw(&mut p, a, b.center(), 19.0, ink);
                let digit = (m.screen + 1).to_string();
                p.text(&digit, b.center().x - 3.0, b.center().y - 1.5, 10.0, ink);
            }
            Action::ToggleHidden => {
                let c = b.center();
                icons::draw(&mut p, a, c, 19.0, ink);
                if m.hidden_from_share {
                    p.line(&[c + pt(-7.0, -7.0), c + pt(7.0, 7.0)], 1.6, ink);
                }
            }
            _ => icons::draw(&mut p, a, b.center(), 18.0, ink),
        }
    }
    p.image
}
