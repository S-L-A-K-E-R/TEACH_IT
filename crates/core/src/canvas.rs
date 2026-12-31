//! Composes background, finished ink and the stroke being drawn into pixels,
//! touching only what changed.

use crate::brush::{BrushKind, Nib, Texture};
use crate::color::Color;
use crate::document::{Change, Document, Item};
use crate::geom::{pt, IRect, Point, View};
use crate::image::Image;
use crate::raster::{over, Mask, Paint};
use crate::smoothing::InkPoint;
use crate::text;

pub enum Background {
    /// The live screen shows through. When `catch_input` is set every pixel is
    /// made imperceptibly opaque, which is what makes the system send clicks
    /// to the drawing layer instead of the window below.
    Clear {
        catch_input: bool,
    },
    Solid(Color),
    /// A picture of the screen, for zooming.
    Picture(Image),
}

impl Background {
    /// Fills `out` with the background of pixels starting at (`x0`, `y`).
    fn fill_row(&self, out: &mut [u32], x0: i32, y: i32, view: &View) {
        match self {
            Background::Clear { catch_input } => {
                out.fill(if *catch_input { 0x0100_0000 } else { 0 });
            }
            Background::Solid(c) => out.fill(c.opaque()),
            Background::Picture(img) => sample_row(img, out, x0, y, view),
        }
    }
}

fn sample_row(img: &Image, out: &mut [u32], x0: i32, y: i32, view: &View) {
    let inv = 1.0 / view.scale;
    let w = img.w as usize;
    let sy = ((y as f32 + 0.5 - view.offset.y) * inv - 0.5).clamp(0.0, (img.h - 1) as f32);
    let (y_top, fy) = (sy as usize, ((sy - sy.floor()) * 256.0) as u32);
    let top = &img.data[y_top * w..(y_top + 1) * w];
    let y_low = (y_top + 1).min(img.h as usize - 1);
    let low = &img.data[y_low * w..(y_low + 1) * w];
    let max_x = (img.w - 1) as f32;
    for (i, px) in out.iter_mut().enumerate() {
        let sx = ((x0 + i as i32) as f32 + 0.5 - view.offset.x) * inv - 0.5;
        let sx = sx.clamp(0.0, max_x);
        let (xl, fx) = (sx as usize, ((sx - sx.floor()) * 256.0) as u32);
        let xr = (xl + 1).min(w - 1);
        let a = blend256(top[xl], top[xr], fx);
        let b = blend256(low[xl], low[xr], fx);
        *px = blend256(a, b, fy) | 0xFF00_0000;
    }
}

#[inline]
fn blend256(a: u32, b: u32, t: u32) -> u32 {
    let rb = ((a & 0xFF_00FF) * (256 - t) + (b & 0xFF_00FF) * t) >> 8;
    let g = ((a & 0x00_FF00) * (256 - t) + (b & 0x00_FF00) * t) >> 8;
    (rb & 0xFF_00FF) | (g & 0x00_FF00)
}

/// The unfinished stroke, shape or text.
struct Wet {
    mask: Mask,
    paint: Paint,
    touched: IRect,
    /// Freehand points already stamped into the mask.
    stamped: usize,
}

pub struct Canvas {
    size: IRect,
    view: View,
    background: Background,
    ink: Vec<u32>,
    wet: Option<Wet>,
    stale_ink: IRect,
    dirty: IRect,
}

impl Canvas {
    pub fn new(w: i32, h: i32, background: Background) -> Canvas {
        let size = IRect::of_size(w, h);
        Canvas {
            size,
            view: View::default(),
            background,
            ink: vec![0; size.area()],
            wet: None,
            stale_ink: size,
            dirty: size,
        }
    }

    pub fn size(&self) -> (i32, i32) {
        (self.size.x1, self.size.y1)
    }

    pub fn view(&self) -> View {
        self.view
    }

    pub fn set_view(&mut self, view: View) {
        if view != self.view {
            self.view = view;
            self.invalidate_all();
        }
    }

    pub fn background(&self) -> &Background {
        &self.background
    }

    pub fn set_background(&mut self, background: Background) {
        self.background = background;
        self.dirty = self.size;
    }

    pub fn invalidate_all(&mut self) {
        self.stale_ink = self.size;
        self.dirty = self.size;
    }

    pub fn invalidate(&mut self, change: Change) {
        match change {
            Change::Everything => self.invalidate_all(),
            Change::Area(b) => {
                let r = self.view.bounds_to_pixels(b).intersect(&self.size);
                self.stale_ink = self.stale_ink.union(&r);
                self.dirty = self.dirty.union(&r);
            }
        }
    }

    pub fn is_dirty(&self) -> bool {
        !self.dirty.is_empty()
    }

    // ---- the stroke being drawn ------------------------------------------

    fn anchored(&self, paint: Paint) -> Paint {
        Paint {
            origin: self.view.to_canvas(pt(0.0, 0.0)),
            unit: 1.0 / self.view.scale,
            ..paint
        }
    }

    fn wet_mut(&mut self, paint: Paint) -> &mut Wet {
        let paint = self.anchored(paint);
        let size = self.size;
        let wet = self.wet.get_or_insert_with(|| Wet {
            mask: Mask::new(size),
            paint,
            touched: IRect::EMPTY,
            stamped: 0,
        });
        wet.paint = paint;
        wet
    }

    /// Extends the freehand stroke being drawn with its newest points.
    pub fn grow_wet(&mut self, brush: Option<BrushKind>, color: Color, points: &[InkPoint]) {
        let view = self.view;
        let (nib, paint) = style_of(brush, color);
        let glow = paint.texture == Texture::Glow;
        let wet = self.wet_mut(paint);
        let mut touched = IRect::EMPTY;
        while wet.stamped < points.len() {
            let piece = curve_piece(points, wet.stamped, &view);
            touched = touched.union(&wet.mask.polyline(&piece, nib, glow));
            wet.stamped += 1;
        }
        wet.touched = wet.touched.union(&touched);
        self.dirty = self.dirty.union(&touched);
    }

    /// Replaces what is being drawn, for shapes and text that change shape.
    pub fn replace_wet(&mut self, item: &Item, caret: Option<(Point, f32)>) {
        self.reset_wet();
        let view = self.view;
        let wet = self.wet_mut(paint_of(item));
        let clip = wet.mask.rect();
        let mut touched = item
            .bounds()
            .map_or(IRect::EMPTY, |b| view.bounds_to_pixels(b).intersect(&clip));
        stamp_item(&mut wet.mask, item, &view);
        if let Some((top, height)) = caret {
            let r = (height * view.scale * 0.03).max(0.8);
            let ip = |p: Point| InkPoint {
                p: view.to_pixel(p),
                r,
            };
            let bottom = top + pt(0.0, height);
            touched = touched.union(&wet.mask.capsule(ip(top), ip(bottom), Nib::Round, false));
        }
        wet.touched = touched;
        self.dirty = self.dirty.union(&touched);
    }

    /// Empties the wet layer but keeps its memory for the next frame.
    fn reset_wet(&mut self) {
        if let Some(wet) = &mut self.wet {
            wet.mask.clear(wet.touched);
            self.dirty = self.dirty.union(&wet.touched);
            wet.touched = IRect::EMPTY;
            wet.stamped = 0;
        }
    }

    pub fn drop_wet(&mut self) {
        if let Some(wet) = self.wet.take() {
            self.dirty = self.dirty.union(&wet.touched);
        }
    }

    /// Paints an item just added on top of the document, without redrawing
    /// everything below it.
    pub fn commit(&mut self, item: &Item) {
        self.drop_wet();
        let Some(bounds) = item.bounds() else { return };
        let area = self.view.bounds_to_pixels(bounds).intersect(&self.size);
        self.dirty = self.dirty.union(&area);
        if area.is_empty() || !self.stale_ink.is_empty() {
            self.stale_ink = self.stale_ink.union(&area);
            return;
        }
        let (w, view) = (self.size.x1 as usize, self.view);
        let rows = &mut self.ink[area.y0 as usize * w..area.y1 as usize * w];
        in_bands(rows, w, area, |rows, band| {
            paint_item(rows, w, band, item, &view)
        });
    }

    // ---- output ----------------------------------------------------------

    /// Brings `out` (same size as the canvas) up to date and returns the
    /// rectangle that changed.
    pub fn compose(&mut self, doc: &Document, out: &mut [u32]) -> IRect {
        self.refresh_ink(doc);
        let dirty = std::mem::replace(&mut self.dirty, IRect::EMPTY).intersect(&self.size);
        if dirty.is_empty() {
            return dirty;
        }
        let w = self.size.x1 as usize;
        let rows = &mut out[dirty.y0 as usize * w..dirty.y1 as usize * w];
        let (ink, wet, view) = (&self.ink, &self.wet, &self.view);
        let background = &self.background;
        in_bands(rows, w, dirty, |rows, band| {
            let (x0, x1) = (band.x0 as usize, band.x1 as usize);
            let mut line = vec![0u32; x1 - x0];
            for (y, row) in (band.y0..band.y1).zip(rows.chunks_exact_mut(w)) {
                line.copy_from_slice(&ink[y as usize * w + x0..y as usize * w + x1]);
                if let Some(wet) = wet {
                    let t = wet.touched;
                    if y >= t.y0 && y < t.y1 {
                        wet.paint.apply_row(
                            &mut line,
                            wet.mask.row(y, band.x0, band.x1),
                            band.x0,
                            y,
                        );
                    }
                }
                let row = &mut row[x0..x1];
                background.fill_row(row, band.x0, y, view);
                for (px, ink) in row.iter_mut().zip(&line) {
                    *px = over(*ink, *px);
                }
            }
        });
        dirty
    }

    fn refresh_ink(&mut self, doc: &Document) {
        let area = std::mem::replace(&mut self.stale_ink, IRect::EMPTY).intersect(&self.size);
        if area.is_empty() {
            return;
        }
        let (w, view) = (self.size.x1 as usize, self.view);
        let visible: Vec<&Item> = doc
            .items()
            .iter()
            .filter(|i| {
                i.bounds()
                    .is_some_and(|b| !view.bounds_to_pixels(b).intersect(&area).is_empty())
            })
            .collect();
        let rows = &mut self.ink[area.y0 as usize * w..area.y1 as usize * w];
        in_bands(rows, w, area, |rows, band| {
            for row in rows.chunks_exact_mut(w) {
                row[band.x0 as usize..band.x1 as usize].fill(0);
            }
            for item in &visible {
                paint_item(rows, w, band, item, &view);
            }
        });
    }
}

/// Splits rows of a picture between threads when there is enough to do.
/// `rows` starts at `area.y0`.
fn in_bands(rows: &mut [u32], w: usize, area: IRect, work: impl Fn(&mut [u32], IRect) + Sync) {
    let threads = if area.area() < 300_000 {
        1
    } else {
        std::thread::available_parallelism().map_or(1, |n| n.get().min(8))
    };
    if threads == 1 {
        return work(rows, area);
    }
    let step = (area.height() as usize).div_ceil(threads);
    std::thread::scope(|s| {
        for (i, chunk) in rows.chunks_mut(step * w).enumerate() {
            let y0 = area.y0 + (i * step) as i32;
            let band = IRect::new(area.x0, y0, area.x1, y0 + (chunk.len() / w) as i32);
            let work = &work;
            s.spawn(move || work(chunk, band));
        }
    });
}

fn style_of(brush: Option<BrushKind>, color: Color) -> (Nib, Paint) {
    match brush {
        Some(b) => {
            let spec = b.spec();
            (spec.nib, Paint::brush(color, &spec))
        }
        None => (
            Nib::Round,
            Paint {
                erase: true,
                ..Paint::solid(color)
            },
        ),
    }
}

fn paint_of(item: &Item) -> Paint {
    match item {
        Item::Stroke { brush, color, .. } => style_of(Some(*brush), *color).1,
        Item::Erase { .. } => style_of(None, Color::BLACK).1,
        Item::Text { color, .. } => Paint::solid(*color),
    }
}

/// Paints an item over `rows`, full-width rows starting at `clip.y0`.
fn paint_item(rows: &mut [u32], w: usize, clip: IRect, item: &Item, view: &View) {
    let Some(b) = item.bounds() else { return };
    let area = view.bounds_to_pixels(b).intersect(&clip);
    if area.is_empty() {
        return;
    }
    let mut mask = Mask::new(area);
    stamp_item(&mut mask, item, view);
    let paint = Paint {
        origin: view.to_canvas(pt(0.0, 0.0)),
        unit: 1.0 / view.scale,
        ..paint_of(item)
    };
    for y in area.y0..area.y1 {
        let s = (y - clip.y0) as usize * w;
        let row = &mut rows[s + area.x0 as usize..s + area.x1 as usize];
        paint.apply_row(row, mask.row(y, area.x0, area.x1), area.x0, y);
    }
}

fn stamp_item(mask: &mut Mask, item: &Item, view: &View) {
    let curve = |mask: &mut Mask, points: &[InkPoint], nib: Nib, glow: bool| {
        for i in 0..points.len() {
            mask.polyline(&curve_piece(points, i, view), nib, glow);
        }
    };
    match item {
        Item::Stroke {
            brush,
            curved,
            lines,
            ..
        } => {
            let spec = brush.spec();
            let glow = spec.texture == Texture::Glow;
            for line in lines {
                if *curved {
                    curve(mask, line, spec.nib, glow);
                } else {
                    let px: Vec<InkPoint> = line.iter().map(|q| place(*q, view)).collect();
                    mask.polyline(&px, spec.nib, glow);
                }
            }
        }
        Item::Erase { points } => curve(mask, points, Nib::Round, false),
        Item::Text { text, size, at, .. } => {
            text::draw(mask, text, size * view.scale, view.to_pixel(*at));
        }
    }
}

fn place(q: InkPoint, view: &View) -> InkPoint {
    InkPoint {
        p: view.to_pixel(q.p),
        r: q.r * view.scale,
    }
}

/// The part of the curve that point `i` adds, in pixels: a quadratic arc
/// through the middle points, then a straight tail up to the point itself.
fn curve_piece(points: &[InkPoint], i: usize, view: &View) -> Vec<InkPoint> {
    let at = |i: usize| place(points[i], view);
    let mix = |a: InkPoint, b: InkPoint, t: f32| InkPoint {
        p: a.p.lerp(b.p, t),
        r: a.r + (b.r - a.r) * t,
    };
    let end = at(i);
    if i == 0 {
        return vec![end];
    }
    let ctrl = at(i - 1);
    let start = if i == 1 {
        ctrl
    } else {
        mix(at(i - 2), ctrl, 0.5)
    };
    let mid = mix(ctrl, end, 0.5);
    let span = start.p.distance(ctrl.p) + ctrl.p.distance(mid.p);
    let steps = (span / 3.0).ceil().clamp(1.0, 24.0) as usize;
    let mut out = Vec::with_capacity(steps + 2);
    for s in 0..=steps {
        let t = s as f32 / steps as f32;
        out.push(mix(mix(start, ctrl, t), mix(ctrl, mid, t), t));
    }
    out.push(end);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(y: f32, brush: BrushKind) -> Item {
        Item::Stroke {
            brush,
            color: Color::BLACK,
            curved: true,
            lines: vec![(0..20)
                .map(|i| InkPoint {
                    p: pt(20.0 + i as f32 * 5.0, y),
                    r: 4.0,
                })
                .collect()],
        }
    }

    fn board() -> Canvas {
        Canvas::new(160, 100, Background::Solid(Color::WHITE))
    }

    #[test]
    fn incremental_and_full_rendering_agree() {
        for brush in BrushKind::ALL {
            let (mut doc, mut c) = (Document::default(), board());
            let mut a = vec![0; 16000];
            c.compose(&doc, &mut a);
            for y in [30.0, 34.0, 60.0] {
                let item = line(y, brush);
                doc.add(item.clone());
                c.commit(&item);
                c.compose(&doc, &mut a);
            }
            let mut b = vec![0; 16000];
            board().compose(&doc, &mut b);
            assert_eq!(a, b, "{brush:?}");
        }
    }

    #[test]
    fn undo_restores_the_exact_picture() {
        let (mut doc, mut c) = (Document::default(), board());
        let mut out = vec![0; 16000];
        let first = line(30.0, BrushKind::Pen);
        doc.add(first.clone());
        c.commit(&first);
        c.compose(&doc, &mut out);
        let before = out.clone();
        let second = line(32.0, BrushKind::Highlighter);
        doc.add(second.clone());
        c.commit(&second);
        c.compose(&doc, &mut out);
        assert_ne!(before, out);
        let change = doc.undo().unwrap();
        c.invalidate(change);
        c.compose(&doc, &mut out);
        assert_eq!(before, out);
    }

    #[test]
    fn eraser_reveals_the_screen_below() {
        let mut doc = Document::default();
        doc.add(line(50.0, BrushKind::Marker));
        doc.add(Item::Erase {
            points: vec![InkPoint {
                p: pt(60.0, 50.0),
                r: 12.0,
            }],
        });
        let mut c = Canvas::new(160, 100, Background::Clear { catch_input: false });
        let mut out = vec![0; 16000];
        c.compose(&doc, &mut out);
        assert_eq!(out[50 * 160 + 60], 0);
        assert_eq!(out[50 * 160 + 100], 0xFF00_0000);
    }

    #[test]
    fn untouched_pixels_are_not_redrawn() {
        let (mut doc, mut c) = (Document::default(), board());
        let mut out = vec![0; 16000];
        c.compose(&doc, &mut out);
        let item = line(50.0, BrushKind::Pen);
        doc.add(item.clone());
        c.commit(&item);
        let r = c.compose(&doc, &mut out);
        assert!(r.y0 > 35 && r.y1 < 65, "{r:?}");
        assert!(c.compose(&doc, &mut out).is_empty());
    }

    #[test]
    fn a_picture_at_normal_size_is_exact() {
        let mut img = Image::new(16, 16);
        for (i, p) in img.data.iter_mut().enumerate() {
            *p = 0xFF00_0000 | (i as u32 * 7919);
        }
        let mut c = Canvas::new(16, 16, Background::Picture(img.clone()));
        let mut out = vec![0; 256];
        c.compose(&Document::default(), &mut out);
        assert_eq!(out, img.data);
    }
}
