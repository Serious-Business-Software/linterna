//! Authentic 16-color Mattel Intellivision STIC (AY-3-8900) palette and integer perceptual sRGB quantization.

use game::{Color, Rgba};

/// The 16 hardware colors of the Mattel Intellivision STIC: 8 Primary (`0..=7`) and 8 Pastel (`8..=15`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum SticColor {
    Black = 0,
    Blue = 1,
    Red = 2,
    Tan = 3,
    DarkGreen = 4,
    Green = 5,
    Yellow = 6,
    White = 7,
    Grey = 8,
    Cyan = 9,
    Orange = 10,
    Brown = 11,
    Pink = 12,
    LightBlue = 13,
    YellowGreen = 14,
    Purple = 15,
}

impl SticColor {
    /// Converts a 4-bit STIC color index (`0..=15`, masked with `0x0F`) into its enum variant.
    pub const fn from_index(index: u8) -> SticColor {
        match index & 0x0F {
            0 => SticColor::Black,
            1 => SticColor::Blue,
            2 => SticColor::Red,
            3 => SticColor::Tan,
            4 => SticColor::DarkGreen,
            5 => SticColor::Green,
            6 => SticColor::Yellow,
            7 => SticColor::White,
            8 => SticColor::Grey,
            9 => SticColor::Cyan,
            10 => SticColor::Orange,
            11 => SticColor::Brown,
            12 => SticColor::Pink,
            13 => SticColor::LightBlue,
            14 => SticColor::YellowGreen,
            _ => SticColor::Purple,
        }
    }
}

/// Canonical sRGB triples for the 16 Mattel Intellivision STIC colors (`0..16`).
pub const PALETTE_RGB: [[u8; 3]; 16] = [
    [0x0C, 0x00, 0x05], // 0: Black
    [0x00, 0x2D, 0xFF], // 1: Blue
    [0xFF, 0x3D, 0x10], // 2: Red
    [0xC9, 0xCF, 0xAB], // 3: Tan
    [0x38, 0x6B, 0x3F], // 4: Dark Green
    [0x00, 0xA7, 0x56], // 5: Green
    [0xFA, 0xEA, 0x50], // 6: Yellow
    [0xFF, 0xFC, 0xFF], // 7: White
    [0xA7, 0xA8, 0xA8], // 8: Grey
    [0x5A, 0xCB, 0xFF], // 9: Cyan
    [0xFF, 0xA6, 0x00], // 10: Orange
    [0x55, 0x5B, 0x00], // 11: Brown
    [0xFF, 0x32, 0x76], // 12: Pink / Magenta
    [0xBD, 0x95, 0xFF], // 13: Light Blue
    [0x6C, 0xCD, 0x30], // 14: Yellow-Green
    [0xC8, 0x1A, 0x7D], // 15: Purple
];

/// Canonical opaque RGBA quads for the 16 Mattel Intellivision STIC colors (`0..16`).
pub const PALETTE_RGBA: [[u8; 4]; 16] = [
    [0x0C, 0x00, 0x05, 0xFF],
    [0x00, 0x2D, 0xFF, 0xFF],
    [0xFF, 0x3D, 0x10, 0xFF],
    [0xC9, 0xCF, 0xAB, 0xFF],
    [0x38, 0x6B, 0x3F, 0xFF],
    [0x00, 0xA7, 0x56, 0xFF],
    [0xFA, 0xEA, 0x50, 0xFF],
    [0xFF, 0xFC, 0xFF, 0xFF],
    [0xA7, 0xA8, 0xA8, 0xFF],
    [0x5A, 0xCB, 0xFF, 0xFF],
    [0xFF, 0xA6, 0x00, 0xFF],
    [0x55, 0x5B, 0x00, 0xFF],
    [0xFF, 0x32, 0x76, 0xFF],
    [0xBD, 0x95, 0xFF, 0xFF],
    [0x6C, 0xCD, 0x30, 0xFF],
    [0xC8, 0x1A, 0x7D, 0xFF],
];

/// Quantizes a Linterna [`Color`] to a 4-bit STIC palette index (`0..=15`), or `None` if transparent.
pub const fn quantize_color(color: Color) -> Option<u8> {
    match color {
        Color::Clear => None,
        Color::Black => Some(SticColor::Black as u8),
        Color::Blue => Some(SticColor::Blue as u8),
        Color::Red => Some(SticColor::Red as u8),
        Color::Green => Some(SticColor::Green as u8),
        Color::Yellow => Some(SticColor::Yellow as u8),
        Color::White => Some(SticColor::White as u8),
        Color::Gray => Some(SticColor::Grey as u8),
        Color::Cyan => Some(SticColor::Cyan as u8),
        Color::Orange => Some(SticColor::Orange as u8),
        Color::Pink => Some(SticColor::Pink as u8),
        Color::Purple => Some(SticColor::Purple as u8),
        Color::Dim => Some(SticColor::DarkGreen as u8),
        Color::Rgba(rgba) => quantize_rgba(rgba),
    }
}

/// Quantizes an arbitrary [`Rgba`] to the closest 4-bit STIC color (`0..=15`), or `None` when `a < 64`.
pub const fn quantize_rgba(rgba: Rgba) -> Option<u8> {
    if rgba.a < 64 {
        return None;
    }
    Some(nearest_palette_rgb([rgba.r, rgba.g, rgba.b], 16))
}

/// Quantizes an [`Rgba`] restricted to the 8 Primary STIC colors (`0..=7`), used where hardware limits BG/FG.
pub const fn quantize_primary_rgb(rgb: [u8; 3]) -> u8 {
    nearest_palette_rgb(rgb, 8)
}

const fn nearest_palette_rgb(rgb: [u8; 3], limit: usize) -> u8 {
    let r = rgb[0] as i32;
    let g = rgb[1] as i32;
    let b = rgb[2] as i32;
    let mut best_idx: u8 = 0;
    let mut best_dist: i32 = i32::MAX;
    let mut i = 0;
    while i < limit {
        let pr = PALETTE_RGB[i][0] as i32;
        let pg = PALETTE_RGB[i][1] as i32;
        let pb = PALETTE_RGB[i][2] as i32;
        let dr = r - pr;
        let dg = g - pg;
        let db = b - pb;
        // Integer perceptual luma-weighted distance: zero floats.
        let dist = 3 * dr * dr + 4 * dg * dg + 2 * db * db;
        if dist < best_dist {
            best_dist = dist;
            best_idx = i as u8;
        }
        i += 1;
    }
    best_idx
}
