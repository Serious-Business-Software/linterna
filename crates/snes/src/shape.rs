//! The pixels of an ellipse.

use alloc::vec;
use alloc::vec::Vec;

/// For each row of an ellipse that fills `w` by `h` pixels, its first pixel and the one after its last. A pixel
/// belongs to it when its centre does.
pub(crate) fn ellipse(w: u32, h: u32) -> Vec<[u16; 2]> {
    let (w2, h2) = (u64::from(w) * u64::from(w), u64::from(h) * u64::from(h));
    let mut rows = vec![[0, 0]; h as usize];
    // Twice the distance from the centre to a pixel's, which only grows toward the middle rows.
    let mut from = w.div_ceil(2);
    for y in 0..h.div_ceil(2) {
        let dy = u64::from(h - 1 - 2 * y);
        let left = h2.saturating_sub(dy * dy) * w2;
        while from > 0 {
            let dx = u64::from(w + 1 - 2 * from);
            if dx * dx * h2 > left {
                break;
            }
            from -= 1;
        }
        let row = [from as u16, from.max(w - from) as u16];
        rows[y as usize] = row;
        rows[(h - 1 - y) as usize] = row;
    }
    rows
}
