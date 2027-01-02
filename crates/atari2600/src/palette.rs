//! Authentic Atari 2600 NTSC 128-color TIA palette (`HHHH_LLL0`) and integer quantization.

use game::Color;

/// The 128 NTSC TIA colors (`index = tia_byte >> 1`), as sRGB `[r, g, b]` triples.
/// Bits `7..4` of the TIA color register select one of 16 hues (`0` is grayscale) and bits `3..1`
/// select one of 8 luminance levels; bit `0` is ignored by TIA hardware.
pub const NTSC_PALETTE: [[u8; 3]; 128] = [
    // Hue 0x0_: Grayscale
    [0, 0, 0],
    [64, 64, 64],
    [108, 108, 108],
    [144, 144, 144],
    [176, 176, 176],
    [200, 200, 200],
    [220, 220, 220],
    [236, 236, 236],
    // Hue 0x1_: Gold / Yellow
    [68, 68, 0],
    [100, 100, 16],
    [132, 132, 36],
    [160, 160, 52],
    [184, 184, 64],
    [208, 208, 80],
    [232, 232, 92],
    [252, 252, 104],
    // Hue 0x2_: Orange / Amber
    [112, 40, 0],
    [132, 68, 20],
    [152, 92, 40],
    [172, 120, 60],
    [188, 140, 76],
    [204, 160, 92],
    [220, 180, 104],
    [236, 200, 120],
    // Hue 0x3_: Red-Orange
    [132, 24, 0],
    [152, 52, 24],
    [172, 80, 48],
    [192, 104, 72],
    [208, 128, 92],
    [224, 148, 112],
    [236, 168, 128],
    [252, 188, 148],
    // Hue 0x4_: Red / Crimson
    [136, 0, 0],
    [156, 32, 32],
    [176, 60, 60],
    [192, 88, 88],
    [208, 112, 112],
    [224, 136, 136],
    [236, 160, 160],
    [252, 180, 180],
    // Hue 0x5_: Magenta / Pink-Purple
    [120, 0, 92],
    [140, 32, 116],
    [160, 60, 136],
    [176, 88, 156],
    [192, 112, 176],
    [208, 132, 192],
    [220, 156, 208],
    [236, 176, 224],
    // Hue 0x6_: Purple / Violet
    [72, 0, 120],
    [96, 32, 144],
    [120, 60, 164],
    [140, 88, 184],
    [160, 112, 200],
    [180, 132, 216],
    [196, 156, 232],
    [212, 176, 244],
    // Hue 0x7_: Blue-Violet
    [20, 0, 132],
    [48, 32, 152],
    [76, 60, 172],
    [104, 88, 192],
    [124, 112, 208],
    [148, 136, 224],
    [168, 160, 236],
    [188, 180, 252],
    // Hue 0x8_: Blue
    [0, 0, 136],
    [28, 32, 156],
    [56, 64, 176],
    [80, 92, 192],
    [104, 116, 208],
    [124, 140, 224],
    [144, 164, 236],
    [164, 184, 252],
    // Hue 0x9_: Light Blue / Sky
    [0, 24, 124],
    [28, 56, 144],
    [56, 84, 168],
    [80, 112, 188],
    [104, 136, 204],
    [124, 156, 220],
    [144, 180, 236],
    [164, 200, 252],
    // Hue 0xA_: Cyan / Teal
    [0, 44, 92],
    [28, 76, 120],
    [56, 104, 144],
    [80, 132, 172],
    [104, 156, 192],
    [124, 180, 212],
    [144, 204, 232],
    [164, 224, 252],
    // Hue 0xB_: Blue-Green
    [0, 60, 44],
    [28, 92, 72],
    [56, 124, 100],
    [80, 156, 128],
    [104, 180, 148],
    [124, 208, 172],
    [144, 228, 192],
    [164, 252, 212],
    // Hue 0xC_: Green
    [0, 60, 0],
    [32, 92, 32],
    [64, 124, 64],
    [92, 156, 92],
    [116, 180, 116],
    [140, 208, 140],
    [164, 228, 164],
    [184, 252, 184],
    // Hue 0xD_: Yellow-Green
    [20, 56, 0],
    [52, 92, 28],
    [80, 124, 56],
    [108, 152, 80],
    [132, 180, 104],
    [156, 204, 124],
    [180, 228, 144],
    [200, 252, 164],
    // Hue 0xE_: Olive / Ochre
    [44, 48, 0],
    [76, 80, 28],
    [104, 112, 52],
    [132, 140, 76],
    [156, 168, 100],
    [180, 192, 120],
    [204, 212, 136],
    [224, 236, 156],
    // Hue 0xF_: Brown / Tan
    [68, 40, 0],
    [100, 72, 24],
    [132, 104, 48],
    [160, 132, 68],
    [184, 156, 88],
    [208, 180, 108],
    [232, 204, 124],
    [252, 224, 140],
];

/// Converts an NTSC TIA color register byte (`0x00..=0xFF`, ignoring bit 0) to sRGB `[r, g, b]`.
pub const fn tia_to_rgb(tia: u8) -> [u8; 3] {
    NTSC_PALETTE[(tia >> 1) as usize]
}

/// Quantizes an sRGB triple to the nearest even NTSC TIA color byte (`0x00..=0xFE`) using
/// integer perceptual squared distance (`2*dr^2 + 4*dg^2 + 3*db^2`).
pub fn rgb_to_tia(r: u8, g: u8, b: u8) -> u8 {
    if r <= 14 && g <= 14 && b <= 16 {
        return 0x00;
    }
    let (ri, gi, bi) = (i32::from(r), i32::from(g), i32::from(b));
    let mut best_idx = 0_usize;
    let mut best_dist = u32::MAX;
    for (idx, &[pr, pg, pb]) in NTSC_PALETTE.iter().enumerate() {
        let dr = ri - i32::from(pr);
        let dg = gi - i32::from(pg);
        let db = bi - i32::from(pb);
        let dist = (2 * dr * dr + 4 * dg * dg + 3 * db * db) as u32;
        if dist < best_dist {
            best_dist = dist;
            best_idx = idx;
        }
    }
    (best_idx as u8) << 1
}

/// Quantizes a Linterna [`Color`] to an NTSC TIA color byte, returning `None` for invisible
/// colors (`Color::Clear` or `alpha == 0`).
pub fn color_to_tia(color: Color) -> Option<u8> {
    let rgba = color.rgba();
    if rgba.a == 0 {
        return None;
    }
    Some(match color {
        Color::Black => 0x00,
        Color::White => 0x0E,
        Color::Dim => 0x02,
        Color::Gray => 0x06,
        Color::Yellow => 0x1E,
        Color::Orange => 0x2A,
        Color::Red => 0x44,
        Color::Pink => 0x5A,
        Color::Purple => 0x66,
        Color::Blue => 0x86,
        Color::Cyan => 0xAC,
        Color::Green => 0xC8,
        Color::Clear => return None,
        Color::Rgba(c) => rgb_to_tia(c.r, c.g, c.b),
    })
}
