//! Playdate 400x240 1-bit reflective LCD quantization and preview conversion.

use anyhow::bail;
use render_core::image::RgbaImage;

pub const LCD_COLUMNS: u32 = 400;
pub const LCD_ROWS: u32 = 240;
pub const LCD_ROWSIZE: usize = 52;
pub const LCD_BUFFER_LEN: usize = LCD_ROWS as usize * LCD_ROWSIZE;

const REFLECTIVE_LIGHT: [u8; 4] = [0xB1, 0xAF, 0xA8, 0xFF];
const REFLECTIVE_DARK: [u8; 4] = [0x31, 0x2F, 0x28, 0xFF];
const PURE_WHITE: [u8; 4] = [0xFF, 0xFF, 0xFF, 0xFF];
const PURE_BLACK: [u8; 4] = [0x00, 0x00, 0x00, 0xFF];

const BAYER_4X4: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];

/// 1-bit dithering strategy for RGBA-to-LCD quantization.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Dither {
    #[default]
    Bayer4x4,
    Atkinson,
    Threshold(u8),
}

/// Display quantization settings for the Playdate 1-bit LCD.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DisplayConfig {
    pub dither: Dither,
    /// Contrast adjustment in `-100..=100` (clamped at quantization time).
    pub contrast: i16,
    /// Invert luminance before dithering (`true` swaps light and dark).
    pub invert: bool,
}

#[inline]
fn adjust_luma(r: u8, g: u8, b: u8, contrast: i32, invert: bool) -> u8 {
    let raw = ((54 * u32::from(r) + 183 * u32::from(g) + 19 * u32::from(b)) >> 8) as i32;
    let adjusted = if contrast == 0 {
        raw
    } else {
        ((raw - 128) * (100 + contrast) / 100 + 128).clamp(0, 255)
    } as u8;
    if invert { 255 - adjusted } else { adjusted }
}

/// Quantizes a 400x240 RGBA image into Playdate's MSB-first 1-bit framebuffer (`52`-byte stride).
/// Bit `1` (`0x80 >> (x & 7)`) is light; bit `0` is dark; row bytes `50..52` are always zeroed.
pub fn quantize_rgba_to_lcd(
    image: &RgbaImage,
    cfg: DisplayConfig,
    out: &mut [u8; LCD_BUFFER_LEN],
) -> anyhow::Result<()> {
    let (w, h) = (LCD_COLUMNS as usize, LCD_ROWS as usize);
    if image.width != LCD_COLUMNS || image.height != LCD_ROWS {
        bail!(
            "expected {LCD_COLUMNS}x{LCD_ROWS} RGBA image, got {}x{}",
            image.width,
            image.height
        );
    }
    if image.pixels.len() != w * h * 4 {
        bail!(
            "expected {} RGBA bytes, got {}",
            w * h * 4,
            image.pixels.len()
        );
    }
    out.fill(0);
    let contrast = i32::from(cfg.contrast.clamp(-100, 100));
    match cfg.dither {
        Dither::Bayer4x4 => quantize_per_pixel(&image.pixels, contrast, cfg.invert, out, |x, y| {
            BAYER_4X4[y & 3][x & 3] * 16 + 8
        }),
        Dither::Threshold(t) => {
            quantize_per_pixel(&image.pixels, contrast, cfg.invert, out, |_, _| t)
        }
        Dither::Atkinson => quantize_atkinson(&image.pixels, contrast, cfg.invert, out),
    }
    Ok(())
}

fn quantize_per_pixel(
    pixels: &[u8],
    contrast: i32,
    invert: bool,
    out: &mut [u8; LCD_BUFFER_LEN],
    threshold_at: impl Fn(usize, usize) -> u8,
) {
    let (w, h) = (LCD_COLUMNS as usize, LCD_ROWS as usize);
    for y in 0..h {
        let row_out = &mut out[y * LCD_ROWSIZE..y * LCD_ROWSIZE + 50];
        let row_px = &pixels[y * w * 4..(y + 1) * w * 4];
        for (x, px) in row_px.chunks_exact(4).enumerate() {
            if adjust_luma(px[0], px[1], px[2], contrast, invert) >= threshold_at(x, y) {
                row_out[x >> 3] |= 0x80 >> (x & 7);
            }
        }
    }
}

fn quantize_atkinson(pixels: &[u8], contrast: i32, invert: bool, out: &mut [u8; LCD_BUFFER_LEN]) {
    const W: usize = LCD_COLUMNS as usize;
    const H: usize = LCD_ROWS as usize;
    let mut err = [[0i16; W]; 3];
    for y in 0..H {
        let (cur, next1, next2) = (y % 3, (y + 1) % 3, (y + 2) % 3);
        let row_out = &mut out[y * LCD_ROWSIZE..y * LCD_ROWSIZE + 50];
        let row_px = &pixels[y * W * 4..(y + 1) * W * 4];
        for (x, px) in row_px.chunks_exact(4).enumerate() {
            let luma = i32::from(adjust_luma(px[0], px[1], px[2], contrast, invert));
            let val = (luma + i32::from(err[cur][x])).clamp(0, 255);
            let white = val >= 128;
            if white {
                row_out[x >> 3] |= 0x80 >> (x & 7);
            }
            let q = ((val - if white { 255 } else { 0 }) / 8) as i16;
            for (row, dx) in [
                (cur, 1isize),
                (cur, 2),
                (next1, -1),
                (next1, 0),
                (next1, 1),
                (next2, 0),
            ] {
                let Some(nx) = x.checked_add_signed(dx) else {
                    continue;
                };
                let in_y = row == cur || (row == next1 && y + 1 < H) || (row == next2 && y + 2 < H);
                if nx < W && in_y {
                    err[row][nx] = err[row][nx].saturating_add(q);
                }
            }
        }
        err[cur].fill(0);
    }
}

/// Converts a 1-bit Playdate LCD buffer into an RGBA preview using the warm reflective palette.
pub fn lcd_to_rgba(lcd: &[u8; LCD_BUFFER_LEN]) -> RgbaImage {
    lcd_to_rgba_with(lcd, REFLECTIVE_LIGHT, REFLECTIVE_DARK)
}

/// Converts a 1-bit Playdate LCD buffer into a pure white (`#FFFFFF`) / black (`#000000`) RGBA image.
pub fn lcd_to_rgba_bw(lcd: &[u8; LCD_BUFFER_LEN]) -> RgbaImage {
    lcd_to_rgba_with(lcd, PURE_WHITE, PURE_BLACK)
}

fn lcd_to_rgba_with(lcd: &[u8; LCD_BUFFER_LEN], light: [u8; 4], dark: [u8; 4]) -> RgbaImage {
    let (w, h) = (LCD_COLUMNS as usize, LCD_ROWS as usize);
    let mut pixels = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        let row = &lcd[y * LCD_ROWSIZE..y * LCD_ROWSIZE + 50];
        for x in 0..w {
            let is_light = (row[x >> 3] & (0x80 >> (x & 7))) != 0;
            pixels.extend_from_slice(if is_light { &light } else { &dark });
        }
    }
    RgbaImage {
        width: LCD_COLUMNS,
        height: LCD_ROWS,
        pixels,
    }
}
