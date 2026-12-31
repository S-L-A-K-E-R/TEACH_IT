//! The pens.
//!
//! A pen is pure data. To add one, add a [`BrushKind`], describe it in
//! [`BrushKind::spec`], and it appears in the app with a preview.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BrushKind {
    Pen,
    Marker,
    Ink,
    Pencil,
    Calligraphy,
    Highlighter,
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

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Texture {
    Solid,
    /// Paper grain that lets the background through.
    Grain,
    /// A bright core with a soft halo.
    Glow,
}

#[derive(Clone, Copy, Debug)]
pub struct BrushSpec {
    pub name: &'static str,
    pub nib: Nib,
    pub texture: Texture,
    pub opacity: f32,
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
    pub const ALL: [BrushKind; 7] = [
        BrushKind::Pen,
        BrushKind::Marker,
        BrushKind::Ink,
        BrushKind::Pencil,
        BrushKind::Calligraphy,
        BrushKind::Highlighter,
        BrushKind::Neon,
    ];

    pub fn spec(self) -> BrushSpec {
        let base = BrushSpec {
            name: "",
            nib: Nib::Round,
            texture: Texture::Solid,
            opacity: 1.0,
            pressure: 0.0,
            speed: 0.0,
            taper: 0.0,
            sizes: (1.0, 40.0),
            default_size: 5.0,
        };
        match self {
            BrushKind::Pen => BrushSpec {
                name: "Pen",
                pressure: 0.35,
                ..base
            },
            BrushKind::Marker => BrushSpec {
                name: "Marker",
                sizes: (6.0, 90.0),
                default_size: 16.0,
                ..base
            },
            BrushKind::Ink => BrushSpec {
                name: "Ink brush",
                pressure: 0.85,
                speed: 0.6,
                taper: 3.0,
                sizes: (3.0, 70.0),
                default_size: 14.0,
                ..base
            },
            BrushKind::Pencil => BrushSpec {
                name: "Pencil",
                texture: Texture::Grain,
                opacity: 0.9,
                pressure: 0.5,
                speed: 0.15,
                sizes: (2.0, 30.0),
                ..base
            },
            BrushKind::Calligraphy => BrushSpec {
                name: "Calligraphy",
                nib: Nib::Flat {
                    angle: -std::f32::consts::FRAC_PI_4,
                    ratio: 0.18,
                },
                pressure: 0.2,
                sizes: (4.0, 60.0),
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
                texture: Texture::Glow,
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

    /// How far paint can reach from the center line, for a given radius.
    pub fn reach(&self, radius: f32) -> f32 {
        match self.texture {
            Texture::Glow => radius + glow_reach(radius),
            _ => radius,
        }
    }
}

pub(crate) fn glow_reach(radius: f32) -> f32 {
    radius * 2.5 + 3.0
}
