//! Colors of the interface. Glass adapts to what is behind it: dark ink on
//! light glass over a white page, light ink on dark glass over a dark one.

use teach_core::color::{rgb, Color};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub light: bool,
    /// Icons and main text.
    pub ink: Color,
    /// Secondary text.
    pub soft: Color,
    /// Disabled icons and tracks.
    pub faint: Color,
    /// What the glass is tinted with.
    pub tint: Color,
}

pub const DARK: Theme = Theme {
    light: false,
    ink: rgb(250, 251, 255),
    soft: rgb(196, 204, 222),
    faint: rgb(128, 137, 160),
    tint: rgb(22, 26, 40),
};

pub const LIGHT: Theme = Theme {
    light: true,
    ink: rgb(22, 26, 38),
    soft: rgb(72, 80, 100),
    faint: rgb(140, 148, 166),
    tint: rgb(246, 248, 255),
};

/// The glow of selected things runs from one to the other.
pub const GLOW_A: Color = rgb(64, 156, 255);
pub const GLOW_B: Color = rgb(158, 92, 255);

pub const BASICS: [Color; 8] = [
    rgb(20, 20, 24),
    Color::WHITE,
    rgb(229, 57, 53),
    rgb(251, 140, 0),
    rgb(253, 216, 53),
    rgb(67, 160, 71),
    rgb(30, 136, 229),
    rgb(142, 68, 205),
];
