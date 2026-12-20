//! One decoded Theora picture as 8-bit Y, Cb and Cr planes, cropped to display size and top-down.

use oxideav_theora::PixelFormat;

/// Chroma subsampling of a decoded picture: 4:2:0 halves both axes, 4:2:2 halves the width, 4:4:4 keeps both.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ChromaFormat {
    #[default]
    C420,
    C422,
    C444,
}

impl ChromaFormat {
    pub(crate) fn of(pf: PixelFormat) -> ChromaFormat {
        match pf {
            PixelFormat::Yuv420 => ChromaFormat::C420,
            PixelFormat::Yuv422 => ChromaFormat::C422,
            PixelFormat::Yuv444 => ChromaFormat::C444,
        }
    }

    pub(crate) fn subsampling(self) -> (usize, usize) {
        match self {
            ChromaFormat::C420 => (2, 2),
            ChromaFormat::C422 => (2, 1),
            ChromaFormat::C444 => (1, 1),
        }
    }
}

/// One decoded picture: `y` is `width * height` bytes and `u` and `v` are the chroma planes at `chroma`, all
/// top-down with no padding. The buffers are reused between frames.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlaneFrame {
    pub y: Vec<u8>,
    pub u: Vec<u8>,
    pub v: Vec<u8>,
    pub width: u16,
    pub height: u16,
    pub chroma: ChromaFormat,
}
