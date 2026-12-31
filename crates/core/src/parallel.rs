//! Sharing pixel work between processors.

use crate::geom::IRect;

/// Splits rows of a picture between threads when there is enough to do.
/// `rows` starts at `area.y0`; areas smaller than `busy` stay on one thread.
pub fn in_bands(
    rows: &mut [u32],
    w: usize,
    area: IRect,
    busy: usize,
    work: impl Fn(&mut [u32], IRect) + Sync,
) {
    let threads = if area.area() < busy {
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
