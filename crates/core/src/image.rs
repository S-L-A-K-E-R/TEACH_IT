//! Plain pixel images and PNG encoding.

use crate::color::Color;

/// Opaque or premultiplied pixels, `0xAARRGGBB`, top row first.
#[derive(Clone, Debug)]
pub struct Image {
    pub w: i32,
    pub h: i32,
    pub data: Vec<u32>,
}

impl Image {
    pub fn new(w: i32, h: i32) -> Image {
        Image {
            w,
            h,
            data: vec![0; (w.max(0) * h.max(0)) as usize],
        }
    }

    pub fn color_at(&self, x: i32, y: i32) -> Option<Color> {
        (x >= 0 && y >= 0 && x < self.w && y < self.h)
            .then(|| Color::from_pixel(self.data[(y * self.w + x) as usize]))
    }

    /// Encodes as an opaque PNG, quickly enough to do on every copy.
    pub fn to_png(&self) -> Vec<u8> {
        let rgb: Vec<u8> = self
            .data
            .iter()
            .flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8])
            .collect();
        encode(self.w, self.h, png::ColorType::Rgb, &rgb)
    }

    /// Encodes with transparency.
    pub fn to_png_with_alpha(&self) -> Vec<u8> {
        let rgba: Vec<u8> = self
            .data
            .iter()
            .flat_map(|p| {
                let a = p >> 24;
                let plain = |c: u32| (((c & 255) * 255 + a / 2) / a.max(1)).min(255) as u8;
                [plain(p >> 16), plain(p >> 8), plain(*p), a as u8]
            })
            .collect();
        encode(self.w, self.h, png::ColorType::Rgba, &rgba)
    }
}

fn encode(w: i32, h: i32, color: png::ColorType, data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, w as u32, h as u32);
    enc.set_color(color);
    enc.set_depth(png::BitDepth::Eight);
    enc.set_compression(png::Compression::Fast);
    // Writing to memory with matching sizes cannot fail.
    let mut writer = enc.write_header().expect("png header");
    writer.write_image_data(data).expect("png data");
    writer.finish().expect("png end");
    out
}
