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
        encode(self.w, self.h, png::ColorType::Rgb, &self.to_rgb())
    }

    /// Red, green and blue bytes, row by row.
    pub fn to_rgb(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.data.len() * 3);
        for p in &self.data {
            out.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, *p as u8]);
        }
        out
    }

    /// Reads any PNG as an opaque picture. `None` if it is damaged.
    pub fn from_png(data: &[u8]) -> Option<Image> {
        let mut decoder = png::Decoder::new(std::io::Cursor::new(data));
        decoder.set_transformations(png::Transformations::normalize_to_color8());
        let mut reader = decoder.read_info().ok()?;
        let mut bytes = vec![0; reader.output_buffer_size()?];
        let info = reader.next_frame(&mut bytes).ok()?;
        let n = info.color_type.samples();
        let gray = n < 3;
        let pixels = bytes[..info.buffer_size()].chunks_exact(n).map(|c| {
            let [r, g, b] = if gray { [c[0]; 3] } else { [c[0], c[1], c[2]] };
            0xFF00_0000 | (r as u32) << 16 | (g as u32) << 8 | b as u32
        });
        Some(Image {
            w: info.width as i32,
            h: info.height as i32,
            data: pixels.collect(),
        })
    }

    /// A small version that fits in `w`x`h`, each pixel an average.
    pub fn thumbnail(&self, w: i32, h: i32) -> Image {
        let k = (self.w as f32 / w as f32)
            .max(self.h as f32 / h as f32)
            .max(1.0);
        let mut out = Image::new(
            ((self.w as f32 / k) as i32).max(1),
            ((self.h as f32 / k) as i32).max(1),
        );
        let span = |i: i32, max: i32| {
            let from = ((i as f32 * k) as i32).min(max - 1);
            from..(((i + 1) as f32 * k) as i32).clamp(from + 1, max)
        };
        if self.data.is_empty() {
            return out;
        }
        for y in 0..out.h {
            for x in 0..out.w {
                let (mut sum, mut n) = ([0u32; 3], 0);
                for sy in span(y, self.h) {
                    for sx in span(x, self.w) {
                        let p = self.data[(sy * self.w + sx) as usize];
                        sum[0] += p >> 16 & 255;
                        sum[1] += p >> 8 & 255;
                        sum[2] += p & 255;
                        n += 1;
                    }
                }
                let [r, g, b] = sum.map(|s| s / n);
                out.data[(y * out.w + x) as usize] = 0xFF00_0000 | r << 16 | g << 8 | b;
            }
        }
        out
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
