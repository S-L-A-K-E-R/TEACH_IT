//! The pens.
//!
//! A pen is pure data. To add one, add a [`BrushKind`], describe it in
//! [`BrushKind::spec`], and it appears in the app with a preview.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BrushKind {
    /// Even line, for writing.
    Pen,
    /// Thins out when quick, with pointed ends.
    Brush,
    Highlighter,
    /// A bright core with a soft halo.
    Neon,
}

/// The shape of the tip.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Nib {
    Round,
    /// A flat tip: `angle` in radians, `ratio` is thickness over width.
    Flat {
        angle: f32,
        ratio: f32,
    },
}

#[derive(Clone, Copy, Debug)]
pub struct BrushSpec {
    pub name: &'static str,
    pub nib: Nib,
    pub opacity: f32,
    pub glow: bool,
    /// How much pen pressure changes the width (0 = not at all).
    pub pressure: f32,
    /// How much quick movements thin the line (0 = not at all).
    pub speed: f32,
    /// Length of the pointed ends, in multiples of the size.
    pub taper: f32,
    pub sizes: (f32, f32),
    pub default_size: f32,
}

impl BrushKind {
    pub const ALL: [BrushKind; 4] = [
        BrushKind::Pen,
        BrushKind::Brush,
        BrushKind::Highlighter,
        BrushKind::Neon,
    ];

    pub fn spec(self) -> BrushSpec {
        let base = BrushSpec {
            name: "",
            nib: Nib::Round,
            opacity: 1.0,
            glow: false,
            pressure: 0.0,
            speed: 0.0,
            taper: 0.0,
            sizes: (1.0, 60.0),
            default_size: 5.0,
        };
        match self {
            BrushKind::Pen => BrushSpec {
                name: "Pen",
                pressure: 0.35,
                ..base
            },
            BrushKind::Brush => BrushSpec {
                name: "Brush",
                pressure: 0.85,
                speed: 0.6,
                taper: 3.0,
                sizes: (3.0, 70.0),
                default_size: 14.0,
                ..base
            },
            BrushKind::Highlighter => BrushSpec {
                name: "Highlighter",
                nib: Nib::Flat {
                    angle: std::f32::consts::FRAC_PI_2,
                    ratio: 0.35,
                },
                opacity: 0.4,
                sizes: (10.0, 90.0),
                default_size: 28.0,
                ..base
            },
            BrushKind::Neon => BrushSpec {
                name: "Neon",
                glow: true,
                pressure: 0.3,
                sizes: (2.0, 40.0),
                default_size: 6.0,
                ..base
            },
        }
    }
}

impl BrushSpec {
    /// Radius of the tip for a size, a pressure (0..1) and a speed (0..1).
    pub fn radius(&self, size: f32, pressure: Option<f32>, speed: f32) -> f32 {
        let press = match pressure {
            Some(p) => 1.0 - self.pressure + self.pressure * 1.4 * p.clamp(0.0, 1.0),
            None => 1.0,
        };
        let quick = 1.0 - self.speed * speed.clamp(0.0, 1.0);
        (size * 0.5 * press * quick).max(0.3)
    }

    /// How far paint reaches from the center line, for a given radius.
    pub fn reach(&self, radius: f32) -> f32 {
        if self.glow {
            radius + glow_reach(radius)
        } else {
            radius
        }
    }
}

pub(crate) fn glow_reach(radius: f32) -> f32 {
    radius * 2.5 + 3.0
}
