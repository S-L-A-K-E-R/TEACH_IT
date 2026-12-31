//! Colors, and the perceptual OKLCH space the color flower is built on.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

pub const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color { r, g, b }
}

impl Color {
    pub const WHITE: Color = rgb(255, 255, 255);
    pub const BLACK: Color = rgb(0, 0, 0);

    /// Reads the color of a `0xAARRGGBB` pixel, ignoring alpha.
    pub fn from_pixel(p: u32) -> Color {
        rgb((p >> 16) as u8, (p >> 8) as u8, p as u8)
    }

    pub fn opaque(self) -> u32 {
        self.with_alpha(255)
    }

    /// Premultiplied `0xAARRGGBB`.
    pub fn with_alpha(self, a: u32) -> u32 {
        (a << 24)
            | (mul255(self.r as u32, a) << 16)
            | (mul255(self.g as u32, a) << 8)
            | mul255(self.b as u32, a)
    }

    pub fn mix(self, o: Color, t: f32) -> Color {
        let m = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
        rgb(m(self.r, o.r), m(self.g, o.g), m(self.b, o.b))
    }

    /// The same writing on a board of the other kind: what would disappear
    /// (black on black, white on white) is turned around, the rest is kept.
    pub fn readable_on(self, dark: bool) -> Color {
        let o = self.to_oklch();
        let lost = if dark {
            o.l < 0.42
        } else {
            o.l > 0.8 && o.c < 0.05
        };
        if lost {
            let l = 1.0 - o.l * 0.9;
            let c = o.c.min(Oklch::max_chroma(l, o.h));
            Oklch { l, c, ..o }.to_color()
        } else {
            self
        }
    }

    pub fn hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }

    /// Black or white, whichever reads best on this color.
    pub fn contrast(self) -> Color {
        if self.to_oklch().l > 0.68 {
            Color::BLACK
        } else {
            Color::WHITE
        }
    }

    pub fn to_oklch(self) -> Oklch {
        let f = |c: u8| {
            let c = c as f32 / 255.0;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        let (r, g, b) = (f(self.r), f(self.g), f(self.b));
        let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
        let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
        let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
        let lum = 0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s;
        let a = 1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s;
        let bb = 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s;
        Oklch {
            l: lum,
            c: a.hypot(bb),
            h: bb.atan2(a).rem_euclid(std::f32::consts::TAU),
        }
    }
}

#[inline]
pub(crate) fn mul255(a: u32, b: u32) -> u32 {
    let t = a * b + 128;
    (t + (t >> 8)) >> 8
}

/// Lightness, chroma and hue (radians) as the eye perceives them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Oklch {
    pub l: f32,
    pub c: f32,
    pub h: f32,
}

impl Oklch {
    fn to_linear(self) -> [f32; 3] {
        let (a, b) = (self.c * self.h.cos(), self.c * self.h.sin());
        let l = (self.l + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
        let m = (self.l - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
        let s = (self.l - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
        [
            4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s,
            -1.268_438 * l + 2.609_757_4 * m - 0.341_319_38 * s,
            -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s,
        ]
    }

    pub fn in_gamut(self) -> bool {
        self.to_linear()
            .iter()
            .all(|c| (-0.0005..=1.0005).contains(c))
    }

    /// Converts to a displayable color, clipping what the screen cannot show.
    pub fn to_color(self) -> Color {
        let g = |c: f32| {
            let c = c.clamp(0.0, 1.0);
            let v = if c <= 0.003_130_8 {
                c * 12.92
            } else {
                1.055 * c.powf(1.0 / 2.4) - 0.055
            };
            (v * 255.0).round() as u8
        };
        let [r, gg, b] = self.to_linear();
        rgb(g(r), g(gg), g(b))
    }

    /// The most vivid displayable chroma for a lightness and hue.
    pub fn max_chroma(l: f32, h: f32) -> f32 {
        let (mut lo, mut hi) = (0.0, 0.4);
        for _ in 0..12 {
            let mid = (lo + hi) / 2.0;
            if (Oklch { l, c: mid, h }).in_gamut() {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        lo
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oklch_round_trips() {
        for c in [
            rgb(255, 0, 0),
            rgb(12, 200, 90),
            rgb(128, 128, 128),
            Color::WHITE,
            Color::BLACK,
            rgb(30, 60, 250),
        ] {
            let d = c.to_oklch().to_color();
            let close = |a: u8, b: u8| a.abs_diff(b) <= 1;
            assert!(
                close(c.r, d.r) && close(c.g, d.g) && close(c.b, d.b),
                "{c:?} {d:?}"
            );
        }
    }

    #[test]
    fn writing_stays_readable_on_both_boards() {
        assert!(Color::BLACK.readable_on(true).to_oklch().l > 0.9);
        assert!(Color::WHITE.readable_on(false).to_oklch().l < 0.2);
        let red = rgb(229, 57, 53);
        assert_eq!(red.readable_on(true), red);
        assert_eq!(red.readable_on(false), red);
        let yellow = rgb(253, 216, 53);
        assert_eq!(yellow.readable_on(false), yellow);
    }

    #[test]
    fn premultiplies() {
        assert_eq!(rgb(255, 0, 0).with_alpha(128), 0x8080_0000);
        assert_eq!(Color::from_pixel(0xFF12_3456), rgb(0x12, 0x34, 0x56));
    }
}
