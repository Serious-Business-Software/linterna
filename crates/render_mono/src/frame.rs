//! The picture: one bit a pixel, in the order displays take it.

use alloc::{vec, vec::Vec};

/// A picture of black and white pixels. Rows run from the top, each padded to a whole number of 32 pixels, so 400
/// pixels take 52 bytes. The leftmost pixel is the top bit of a row's first byte, and a set bit is white.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    size: [u16; 2],
    stride: usize,
    bytes: Vec<u8>,
}

impl Frame {
    /// A white picture.
    pub fn new(size: [u16; 2]) -> Frame {
        let stride = usize::from(size[0]).div_ceil(32) * 4;
        Frame {
            size,
            stride,
            bytes: vec![255; stride * usize::from(size[1])],
        }
    }

    /// Width and height in pixels.
    pub fn size(&self) -> [u16; 2] {
        self.size
    }

    /// Bytes from one row to the next.
    pub fn stride(&self) -> usize {
        self.stride
    }

    /// Every row, one after another.
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// Row `y` with its padding, or nothing past the last row.
    pub fn row(&self, y: u16) -> &[u8] {
        let start = usize::from(y) * self.stride;
        self.bytes.get(start..start + self.stride).unwrap_or(&[])
    }

    /// Whether the pixel is white; `false` outside the picture.
    pub fn white(&self, x: u16, y: u16) -> bool {
        let byte = self.row(y).get(usize::from(x) / 8);
        x < self.size[0] && byte.is_some_and(|b| b >> (7 - x % 8) & 1 == 1)
    }

    pub(crate) fn row_mut(&mut self, y: i32) -> &mut [u8] {
        let start = y as usize * self.stride;
        &mut self.bytes[start..start + self.stride]
    }
}
