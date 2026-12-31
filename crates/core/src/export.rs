//! Turns saved pictures into something to hand out: one PDF, or WebP files.
//!
//! Pictures go through one at a time, so a long lesson costs no more memory
//! than a short one.

use crate::image::Image;
use std::io::{self, Write};
use std::path::Path;

/// Page width in points: the long side of an A4 sheet. The height follows the
/// picture, so nothing is cropped and no white bars appear.
const PAGE_WIDTH: f32 = 842.0;

/// Writes a PDF with one picture per page, from PNG files.
pub fn pdf<P: AsRef<Path>>(out: &mut impl Write, title: &str, pictures: &[P]) -> io::Result<()> {
    let mut pdf = Pdf {
        out,
        at: 0,
        objects: Vec::new(),
    };
    // The second line tells other programs that the file is not plain text.
    pdf.write(b"%PDF-1.5\n%\xE2\xE3\xCF\xD3\n")?;
    const FIRST_PAGE: usize = 4;
    pdf.object(1, "<< /Type /Catalog /Pages 2 0 R >>")?;
    let kids: String = (0..pictures.len())
        .map(|i| format!("{} 0 R ", FIRST_PAGE + 3 * i))
        .collect();
    let count = pictures.len();
    pdf.object(
        2,
        &format!("<< /Type /Pages /Count {count} /Kids [ {kids}] >>"),
    )?;
    pdf.object(3, &format!("<< /Title {} >>", text(title)))?;
    for (i, path) in pictures.iter().enumerate() {
        let id = FIRST_PAGE + 3 * i;
        let png = Png::read(&std::fs::read(path)?)?;
        let height = PAGE_WIDTH * png.h as f32 / png.w as f32;
        pdf.object(
            id,
            &format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {PAGE_WIDTH} {height:.2}] \
                 /Resources << /XObject << /P {} 0 R >> >> /Contents {} 0 R >>",
                id + 2,
                id + 1
            ),
        )?;
        let place = format!("q {PAGE_WIDTH} 0 0 {height:.2} 0 0 cm /P Do Q");
        pdf.stream(id + 1, "", place.as_bytes())?;
        // PDF understands the compressed rows of a PNG as they are.
        let about = format!(
            "/Type /XObject /Subtype /Image /Width {w} /Height {h} /ColorSpace /DeviceRGB \
             /BitsPerComponent 8 /Filter /FlateDecode \
             /DecodeParms << /Predictor 15 /Colors 3 /BitsPerComponent 8 /Columns {w} >> ",
            w = png.w,
            h = png.h
        );
        pdf.stream(id + 2, &about, &png.rows)?;
    }
    pdf.finish()
}

/// Rewrites a PNG file as WebP, without losing any detail.
pub fn webp(out: impl Write, picture: &Path) -> io::Result<()> {
    let image = Image::from_png(&std::fs::read(picture)?).ok_or_else(damaged)?;
    image_webp::WebPEncoder::new(out)
        .encode(
            &image.to_rgb(),
            image.w as u32,
            image.h as u32,
            image_webp::ColorType::Rgb8,
        )
        .map_err(io::Error::other)
}

fn damaged() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "not a usable picture")
}

/// Text in a PDF, any alphabet.
fn text(s: &str) -> String {
    let units = std::iter::once(0xFEFF).chain(s.encode_utf16());
    let hex: String = units.map(|u| format!("{u:04X}")).collect();
    format!("<{hex}>")
}

struct Pdf<'a, W: Write> {
    out: &'a mut W,
    at: usize,
    /// Where each object starts.
    objects: Vec<(usize, usize)>,
}

impl<W: Write> Pdf<'_, W> {
    fn write(&mut self, data: &[u8]) -> io::Result<()> {
        self.at += data.len();
        self.out.write_all(data)
    }

    fn object(&mut self, id: usize, body: &str) -> io::Result<()> {
        self.objects.push((id, self.at));
        self.write(format!("{id} 0 obj\n{body}\nendobj\n").as_bytes())
    }

    fn stream(&mut self, id: usize, about: &str, data: &[u8]) -> io::Result<()> {
        self.objects.push((id, self.at));
        let len = data.len();
        self.write(format!("{id} 0 obj\n<< {about}/Length {len} >>\nstream\n").as_bytes())?;
        self.write(data)?;
        self.write(b"\nendstream\nendobj\n")
    }

    fn finish(mut self) -> io::Result<()> {
        let table = self.at;
        self.objects.sort_unstable();
        let size = self.objects.len() + 1;
        let mut end = format!("xref\n0 {size}\n0000000000 65535 f \n");
        for (_, at) in &self.objects {
            end += &format!("{at:010} 00000 n \n");
        }
        end += &format!(
            "trailer\n<< /Size {size} /Root 1 0 R /Info 3 0 R >>\nstartxref\n{table}\n%%EOF\n"
        );
        self.write(end.as_bytes())?;
        self.out.flush()
    }
}

struct Png {
    w: u32,
    h: u32,
    rows: Vec<u8>,
}

impl Png {
    /// Takes our own files apart; anything else is converted first, in case a
    /// picture was edited in another app.
    fn read(data: &[u8]) -> io::Result<Png> {
        if let Some(png) = Png::plain(data) {
            return Ok(png);
        }
        let image = Image::from_png(data).ok_or_else(damaged)?;
        Png::plain(&image.to_png()).ok_or_else(damaged)
    }

    /// Only for 8-bit RGB without interlacing.
    fn plain(data: &[u8]) -> Option<Png> {
        let number = |at: usize| Some(u32::from_be_bytes(data.get(at..at + 4)?.try_into().ok()?));
        let mut rows = Vec::new();
        let mut size = None;
        let mut at = 8;
        loop {
            let len = number(at)? as usize;
            let body = data.get(at + 8..(at + 8).checked_add(len)?)?;
            match data.get(at + 4..at + 8)? {
                b"IHDR" => {
                    if body.get(8..13)? != [8, 2, 0, 0, 0] {
                        return None;
                    }
                    size = Some((number(at + 8)?, number(at + 12)?));
                }
                b"IDAT" => rows.extend_from_slice(body),
                b"IEND" => break,
                _ => {}
            }
            at += len + 12;
        }
        let (w, h) = size.filter(|(w, h)| *w > 0 && *h > 0)?;
        Some(Png { w, h, rows })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(w: i32, h: i32) -> Image {
        let mut i = Image::new(w, h);
        for (n, p) in i.data.iter_mut().enumerate() {
            *p = 0xFF00_0000 | (n as u32).wrapping_mul(2_654_435) & 0xFF_FFFF;
        }
        i
    }

    fn folder(name: &str) -> std::path::PathBuf {
        let f = std::env::temp_dir().join(format!("teach-it-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&f).unwrap();
        f
    }

    #[test]
    fn a_pdf_has_a_page_per_picture_and_a_right_table() {
        let dir = folder("pdf");
        let (a, b) = (dir.join("a.png"), dir.join("b.png"));
        std::fs::write(&a, picture(160, 90).to_png()).unwrap();
        // Edited elsewhere: transparency is not what a PDF page expects.
        std::fs::write(&b, picture(50, 80).to_png_with_alpha()).unwrap();
        let mut out = Vec::new();
        pdf(&mut out, "Été", &[a, b]).unwrap();
        if let Ok(keep) = std::env::var("PDF_SAMPLE") {
            std::fs::write(keep, &out).unwrap();
        }
        let s = String::from_utf8_lossy(&out);
        assert!(s.contains("/Count 2"));
        assert!(s.contains("[0 0 842 473.62]"));
        assert!(s.contains("<FEFF00C900740 0E9>".replace(' ', "").as_str()));
        // Every table entry points at its object.
        let find = |what: &[u8]| out.windows(what.len()).rposition(|w| w == what).unwrap();
        let table = find(b"xref\n0 ");
        let text = String::from_utf8_lossy(&out[table..]);
        for (id, line) in text.lines().skip(3).take(9).enumerate() {
            let at: usize = line[..10].parse().unwrap();
            assert!(out[at..].starts_with(format!("{} 0 obj", id + 1).as_bytes()));
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn webp_keeps_every_pixel() {
        let dir = folder("webp");
        let path = dir.join("a.png");
        let image = picture(64, 40);
        std::fs::write(&path, image.to_png()).unwrap();
        let mut out = Vec::new();
        webp(&mut out, &path).unwrap();
        let mut d = image_webp::WebPDecoder::new(io::Cursor::new(&out)).unwrap();
        assert_eq!(d.dimensions(), (64, 40));
        let mut back = vec![0; d.output_buffer_size().unwrap()];
        d.read_image(&mut back).unwrap();
        assert_eq!(back, image.to_rgb());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
