//! Generated sprite bitmaps: RGBA layers for a texture array, alpha-tested (alpha is 0 or 255, never blended).

pub const SPRITE_SIZE: u32 = 32;
pub const SPRITE_FRAMES: u32 = 4;

const N: usize = SPRITE_SIZE as usize;
const CLEAR: [u8; 4] = [0, 0, 0, 0];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpriteKind {
    Enemy = 0,
    Player = 1,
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
