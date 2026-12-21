//! Generated sprite bitmaps: RGBA layers for a texture array, alpha-tested (alpha is 0 or 255, never blended).

pub const SPRITE_SIZE: u32 = 32;
pub const SPRITE_FRAMES: u32 = 4;

const N: usize = SPRITE_SIZE as usize;
const CLEAR: [u8; 4] = [0, 0, 0, 0];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpriteKind {
    Enemy = 0,
    Player = 1,
    /// Fully opaque white; drawn with a palette tint.
    Square = 2,
    /// A white disc of radius 15 px.
    Disc = 3,
    /// `Digit0 + n` is the decimal digit `n`: a white 3x5 font stretched over the whole sprite.
    Digit0 = 4,
    Digit1 = 5,
    Digit2 = 6,
    Digit3 = 7,
    Digit4 = 8,
    Digit5 = 9,
    Digit6 = 10,
    Digit7 = 11,
    Digit8 = 12,
    Digit9 = 13,
}

/// Every kind, so the texture array has `ALL_KINDS * SPRITE_FRAMES` layers.
pub const ALL_KINDS: u32 = SpriteKind::Digit9 as u32 + 1;
/// The kinds `generate_shape_layers` makes, in kind order.
const SHAPE_KINDS: [SpriteKind; 12] = [
    SpriteKind::Square,
    SpriteKind::Disc,
    SpriteKind::Digit0,
    SpriteKind::Digit1,
    SpriteKind::Digit2,
    SpriteKind::Digit3,
    SpriteKind::Digit4,
    SpriteKind::Digit5,
    SpriteKind::Digit6,
    SpriteKind::Digit7,
    SpriteKind::Digit8,
    SpriteKind::Digit9,
];

/// Rows of the 3x5 digit font, three bits per row, most significant bit on the left.
const FONT: [[u8; 5]; 10] = [
    [7, 5, 5, 5, 7],
    [2, 6, 2, 2, 7],
    [7, 1, 7, 4, 7],
    [7, 1, 7, 1, 7],
    [5, 5, 7, 1, 1],
    [7, 4, 7, 1, 7],
    [7, 4, 7, 5, 7],
    [7, 1, 1, 1, 1],
    [7, 5, 7, 5, 7],
    [7, 5, 7, 1, 7],
];

/// Whether cell (`col`, `row`) of `digit` is lit in the 3x5 digit font, the top row 0 and the left column 0.
pub(crate) fn digit_cell(digit: u8, col: usize, row: usize) -> bool {
    FONT[usize::from(digit)][row] >> (2 - col) & 1 == 1
}

/// Layers for the shape kinds (`Square`, `Disc` and the ten digits), in kind order. They use frame 0 only, and
/// the other frames repeat it so the layer index stays `kind * SPRITE_FRAMES + frame`.
pub fn generate_shape_layers() -> Vec<[u8; N * N * 4]> {
    let mut layers = Vec::new();
    for kind in SHAPE_KINDS {
        let layer = shape(kind);
        for _ in 0..SPRITE_FRAMES {
            layers.push(layer);
        }
    }
    layers
}

/// All layers, enemy and player first, then the shapes, indexed `kind * SPRITE_FRAMES + frame`.
pub fn generate_all_layers() -> Vec<[u8; N * N * 4]> {
    let mut layers = generate_sprite_layers();
    layers.extend(generate_shape_layers());
    layers
}

fn shape(kind: SpriteKind) -> [u8; N * N * 4] {
    let mut out = [0u8; N * N * 4];
    for y in 0..N {
        for x in 0..N {
            let on = match kind {
                SpriteKind::Square => true,
                // Radius 15 px in a 32 px sprite: a disc draws at 15/16 of its quad's half size.
                SpriteKind::Disc => within(dist2(x as i32, y as i32, N as i32, N as i32), 15),
                SpriteKind::Enemy | SpriteKind::Player => false,
                digit => {
                    let (col, row) = (x * 3 / N, y * 5 / N);
                    FONT[(digit as u32 - SpriteKind::Digit0 as u32) as usize][row] >> (2 - col) & 1
                        == 1
                }
            };
            if on {
                out[(y * N + x) * 4..][..4].copy_from_slice(&[255; 4]);
            }
        }
    }
    out
}

/// `2 * SPRITE_FRAMES` layers, layer index `kind * SPRITE_FRAMES + frame`.
pub fn generate_sprite_layers() -> Vec<[u8; N * N * 4]> {
    let mut layers = Vec::new();
    for kind in [SpriteKind::Enemy, SpriteKind::Player] {
        for frame in 0..SPRITE_FRAMES {
            layers.push(draw(kind, frame));
        }
    }
    layers
}

fn draw(kind: SpriteKind, frame: u32) -> [u8; N * N * 4] {
    let mut out = [0u8; N * N * 4];
    for y in 0..N {
        for x in 0..N {
            let c = match kind {
                SpriteKind::Enemy => enemy_pixel(x as i32, y as i32, frame as i32),
                SpriteKind::Player => player_pixel(x as i32, y as i32, frame as i32),
                // Shape kinds are made by `shape`, never here.
                _ => CLEAR,
            };
            out[(y * N + x) * 4..][..4].copy_from_slice(&c);
        }
    }
    out
}

/// Squared distance from the sprite centre (between pixels 15 and 16), in half pixels so it stays integral.
fn dist2(x: i32, y: i32, cx2: i32, cy2: i32) -> i32 {
    let dx = 2 * x + 1 - cx2;
    let dy = 2 * y + 1 - cy2;
    dx * dx + dy * dy
}

fn within(d2: i32, radius: i32) -> bool {
    d2 <= 4 * radius * radius
}

fn enemy_pixel(x: i32, y: i32, frame: i32) -> [u8; 4] {
    let d2 = dist2(x, y, N as i32, N as i32);
    if !within(d2, 14) {
        return CLEAR;
    }
    if !within(d2, 12) {
        return [140, 20, 20, 255];
    }
    // A ping-pong bob: the eye row offsets are [0, 1, 2, 1], so frames 1 and 3 are identical and the eyes sink two pixels and return.
    let eye_y = 12 + [0, 1, 2, 1][frame as usize];
    for eye_x in [11, 19] {
        if (x - eye_x).abs() <= 1 && (y - eye_y).abs() <= 1 {
            return [255, 255, 255, 255];
        }
    }
    [220, 60, 40, 255]
}

fn player_pixel(x: i32, y: i32, frame: i32) -> [u8; 4] {
    let d2 = dist2(x, y, N as i32, N as i32);
    if !within(d2, 15) {
        return CLEAR;
    }
    if !within(d2, 13) {
        return [255, 255, 255, 255];
    }
    // A pulsing inner ring: radius 4 to 7 px, growing by frame.
    let ring = 4 + frame;
    if within(d2, ring + 2) && !within(d2, ring) {
        return [20, 110, 150, 255];
    }
    [40, 200, 230, 255]
}
