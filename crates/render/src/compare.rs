//! The render contract's comparison classes for images: Exact, Near and Filtered.

use crate::readback::RgbaImage;

/// How closely two images must agree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    /// Byte-identical.
    Exact,
    /// Every channel within 3.
    Near,
    /// At least 99% of pixels within 4 per channel, every pixel within 16, and a mean absolute error of at most
    /// 1.0 in each channel.
    Filtered,
}

/// How two images of the same size differ.
#[derive(Clone, Debug, PartialEq)]
pub struct Diff {
    /// The largest difference in any channel of any pixel.
    pub max: u8,
    /// The fraction of pixels whose every channel is within 4.
    pub within_4: f64,
    /// The mean absolute difference of each channel (R, G, B, A).
    pub mean: [f64; 4],
}

/// Compares `a` with `b`; an error when their sizes differ.
pub fn diff(a: &RgbaImage, b: &RgbaImage) -> Result<Diff, String> {
    if [a.width, a.height] != [b.width, b.height] || a.pixels.len() != b.pixels.len() {
        let (aw, ah, bw, bh) = (a.width, a.height, b.width, b.height);
        return Err(format!("sizes differ: {aw}x{ah} and {bw}x{bh}"));
    }
    let (mut max, mut close, mut sum) = (0u8, 0usize, [0u64; 4]);
    let pixels = a.pixels.chunks_exact(4).zip(b.pixels.chunks_exact(4));
    for (p, q) in pixels {
        let d: [u8; 4] = std::array::from_fn(|c| p[c].abs_diff(q[c]));
        max = max.max(d.iter().copied().max().unwrap_or(0));
        close += usize::from(d.iter().all(|&v| v <= 4));
        for c in 0..4 {
            sum[c] += u64::from(d[c]);
        }
    }
    let n = (a.pixels.len() / 4).max(1) as f64;
    let within_4 = if a.pixels.is_empty() {
        1.0
    } else {
        close as f64 / n
    };
    Ok(Diff {
        max,
        within_4,
        mean: sum.map(|s| s as f64 / n),
    })
}

impl Diff {
    /// Whether this difference passes `class`.
    pub fn passes(&self, class: Class) -> bool {
        match class {
            Class::Exact => self.max == 0,
            Class::Near => self.max <= 3,
            Class::Filtered => {
                self.within_4 >= 0.99 && self.max <= 16 && self.mean.iter().all(|&m| m <= 1.0)
            }
        }
    }
}

/// Whether `actual` matches `expected` in `class`, with a message naming the difference when it does not.
pub fn check(actual: &RgbaImage, expected: &RgbaImage, class: Class) -> Result<(), String> {
    let d = diff(actual, expected)?;
    if d.passes(class) {
        return Ok(());
    }
    let (max, within, m) = (d.max, d.within_4 * 100.0, d.mean);
    Err(format!(
        "not {class:?}: max channel difference {max}, {within:.2}% of pixels within 4, mean {:.3} {:.3} {:.3} {:.3}",
        m[0], m[1], m[2], m[3]
    ))
}
