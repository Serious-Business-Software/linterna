//! The colours every renderer draws with: the palette, the clear colour and the step from sRGB to linear light.

/// Background colour, in linear space as wgpu expects for an sRGB target.
pub const CLEAR_COLOR: [f64; 4] = [0.05, 0.05, 0.08, 1.0];

/// The 16 sRGB palette colours, in `game::Color` order (entry 0 is `Clear`, never drawn), padded with black.
const PALETTE_SRGB: [[u8; 3]; 16] = {
    let mut out = [[0; 3]; 16];
    let mut i = 0;
    while i < game::draw::PALETTE_SRGB.len() {
        out[i] = game::draw::PALETTE_SRGB[i];
        i += 1;
    }
    out
};

/// The clear colour for a game's background: `CLEAR_COLOR` for `None`, else the palette entry in linear space.
pub fn clear_color(background: Option<game::Color>) -> [f64; 4] {
    match background {
        None => CLEAR_COLOR,
        Some(c) => match c.palette_index() {
            Some(n) => palette_linear()[usize::from(n)].map(f64::from),
            None => {
                let [r, g, b] = c.srgb().map(srgb_to_linear);
                [r, g, b, 1.0].map(f64::from)
            }
        },
    }
}

/// The sRGB value the renderer draws `color` with.
pub fn color_srgb(color: game::Color) -> [u8; 3] {
    color.srgb()
}

/// The palette index `color` packs as: its own, or for `Color::Rgba` the nearest palette entry by sRGB distance
/// (`Clear` when its alpha is 0). Paths that draw custom colours exactly carry them beside the index.
pub fn palette_tint(color: game::Color) -> u8 {
    if let Some(n) = color.palette_index() {
        return n;
    }
    let c = color.rgba();
    if c.a == 0 {
        return 0;
    }
    let distance = |[r, g, b]: [u8; 3]| {
        let d = |x: u8, y: u8| (i32::from(x) - i32::from(y)).pow(2);
        d(r, c.r) + d(g, c.g) + d(b, c.b)
    };
    let named = &game::draw::PALETTE_SRGB;
    (1..named.len())
        .min_by_key(|&n| distance(named[n]))
        .map_or(1, |n| n as u8)
}

/// The palette in linear light, entry `n` being `game::Color` `n`, alpha 1.
pub fn palette_linear() -> [[f32; 4]; 16] {
    let lin = srgb_to_linear;
    PALETTE_SRGB.map(|[r, g, b]| [lin(r), lin(g), lin(b), 1.0])
}

/// One sRGB byte as linear light, 0 to 1.
pub fn srgb_to_linear(b: u8) -> f32 {
    let s = f32::from(b) / 255.0;
    if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

/// Linear light as the nearest sRGB byte: the step back from `srgb_to_linear`, held to 0 and 1.
pub fn linear_to_srgb(v: f32) -> u8 {
    let s = if v <= 0.003_130_8 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0).round() as u8
}
