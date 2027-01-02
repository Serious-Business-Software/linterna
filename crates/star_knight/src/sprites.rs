//! Authored pixel-art sprite sheet for Star Knight, packed as a compile-time valid 64x16 RGBA PNG.
//!
//! Layout (`64 x 16` pixels):
//! - `(0, 0, 16, 16)`: `KNIGHT` (player starfighter: obsidian rim, cerulean wings, white canopy, gold cannons, flame jet)
//! - `(16, 0, 16, 16)`: `COMET` (incoming meteor: dark crust, terracotta rock, amber glow, white-hot core)
//! - `(32, 0, 8, 8)`: `BOLT` (star plasma bolt: cyan outer halo, white core)
//! - `(40, 0, 8, 8)`: `SPARK` (impact star crystal: gold diamond, white center)

use snes::game::{Atlas, AtlasRect, AtlasSprite, SpriteId};

const W: usize = 64;
const H: usize = 16;
const RAW_ROW: usize = 1 + W * 4;
const RAW_LEN: usize = H * RAW_ROW;
// 8 (PNG sig) + 25 (IHDR) + (12 + 2 + 5 + RAW_LEN + 4) (IDAT) + 12 (IEND)
const PNG_LEN: usize = 8 + 25 + 23 + RAW_LEN + 12;

const KNIGHT_ROWS: [&[u8; 16]; 16] = [
    b"....OO..........",
    b"....OBBO........",
    b"....OBWBO.......",
    b"..OOBBWBBOO.....",
    b"..OYBBBBBYOO....",
    b".OOYBBBBBBWBO...",
    b"ORRBBBBBBBBWWBOO",
    b"ORYBBBBBBBBWWWBO",
    b"ORYBBBBBBBBWWWBO",
    b"ORRBBBBBBBBWWBOO",
    b".OOYBBBBBBWBO...",
    b"..OYBBBBBYOO....",
    b"..OOBBWBBOO.....",
    b"....OBWBO.......",
    b"....OBBO........",
    b"....OO..........",
];

const COMET_ROWS: [&[u8; 16]; 16] = [
    b".....OOOOOO.....",
    b"...OOTTTTTTOO...",
    b"..OOTTAATTTTOO..",
    b".OOTTTAAATTTTTO.",
    b".OTTTAAWWATTTTO.",
    b"OOTTTAAWWATTTTOO",
    b"OTTTTTAAATTTTTTO",
    b"OTTTTTTTTAAATTTO",
    b"OTTTAAATTAWWATTO",
    b"OTTTAAATTTAAATTO",
    b"OOTTTTTTTTTTTTOO",
    b".OTTTTTAAATTTTO.",
    b".OOTTTTAAATTTTO.",
    b"..OOTTTTTTTTOO..",
    b"...OOTTTTTTOO...",
    b".....OOOOOO.....",
];

const BOLT_ROWS: [&[u8; 8]; 8] = [
    b"........",
    b"..OOOO..",
    b".OCCCCO.",
    b"OCCWWCCO",
    b"OCCWWCCO",
    b".OCCCCO.",
    b"..OOOO..",
    b"........",
];

const SPARK_ROWS: [&[u8; 8]; 8] = [
    b"...OO...",
    b"..OYYO..",
    b".OYWWYO.",
    b"OYWWWWYO",
    b"OYWWWWYO",
    b".OYWWYO.",
    b"..OYYO..",
    b"...OO...",
];

const fn palette_color(code: u8) -> [u8; 4] {
    match code {
        b'O' => [16, 20, 44, 255],
        b'B' => [72, 160, 248, 255],
        b'W' => [248, 248, 255, 255],
        b'Y' => [248, 208, 56, 255],
        b'R' => [248, 72, 64, 255],
        b'T' => [200, 80, 48, 255],
        b'A' => [248, 168, 48, 255],
        b'C' => [56, 232, 248, 255],
        _ => [0, 0, 0, 0],
    }
}

const fn pixel_at(x: usize, y: usize) -> [u8; 4] {
    let code = if x < 16 {
        KNIGHT_ROWS[y][x]
    } else if x < 32 {
        COMET_ROWS[y][x - 16]
    } else if x < 40 && y < 8 {
        BOLT_ROWS[y][x - 32]
    } else if x < 48 && y < 8 {
        SPARK_ROWS[y][x - 40]
    } else {
        b'.'
    };
    palette_color(code)
}

const fn crc32_step(mut crc: u32, byte: u8) -> u32 {
    crc ^= byte as u32;
    let mut bit = 0;
    while bit < 8 {
        if (crc & 1) != 0 {
            crc = (crc >> 1) ^ 0xEDB8_8320;
        } else {
            crc >>= 1;
        }
        bit += 1;
    }
    crc
}

const fn crc32_slice(buf: &[u8], start: usize, end: usize) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    let mut i = start;
    while i < end {
        crc = crc32_step(crc, buf[i]);
        i += 1;
    }
    !crc
}

const fn build_atlas_png() -> [u8; PNG_LEN] {
    let mut out = [0u8; PNG_LEN];
    // 1. PNG signature (8 bytes)
    let sig = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut i = 0;
    while i < 8 {
        out[i] = sig[i];
        i += 1;
    }

    // 2. IHDR chunk (25 bytes at 8..33)
    out[8] = 0;
    out[9] = 0;
    out[10] = 0;
    out[11] = 13;
    out[12] = b'I';
    out[13] = b'H';
    out[14] = b'D';
    out[15] = b'R';
    out[16] = 0;
    out[17] = 0;
    out[18] = 0;
    out[19] = W as u8;
    out[20] = 0;
    out[21] = 0;
    out[22] = 0;
    out[23] = H as u8;
    out[24] = 8; // bit depth 8
    out[25] = 6; // color type RGBA
    out[26] = 0; // deflate
    out[27] = 0; // standard filtering
    out[28] = 0; // non-interlaced
    let ihdr_crc = crc32_slice(&out, 12, 29).to_be_bytes();
    out[29] = ihdr_crc[0];
    out[30] = ihdr_crc[1];
    out[31] = ihdr_crc[2];
    out[32] = ihdr_crc[3];

    // 3. IDAT chunk at 33..(33 + 12 + 11 + RAW_LEN)
    let idat_data_len = (11 + RAW_LEN) as u32;
    let idat_len_be = idat_data_len.to_be_bytes();
    out[33] = idat_len_be[0];
    out[34] = idat_len_be[1];
    out[35] = idat_len_be[2];
    out[36] = idat_len_be[3];
    out[37] = b'I';
    out[38] = b'D';
    out[39] = b'A';
    out[40] = b'T';
    // zlib header (CMF = 0x78, FLG = 0x01; 0x7801 % 31 == 0)
    out[41] = 0x78;
    out[42] = 0x01;
    // Stored DEFLATE block header (BFINAL=1, BTYPE=00 -> 0x01)
    out[43] = 0x01;
    let raw_u16 = RAW_LEN as u16;
    let nlen_u16 = !raw_u16;
    let len_le = raw_u16.to_le_bytes();
    let nlen_le = nlen_u16.to_le_bytes();
    out[44] = len_le[0];
    out[45] = len_le[1];
    out[46] = nlen_le[0];
    out[47] = nlen_le[1];

    let mut pos = 48;
    let mut s1: u32 = 1;
    let mut s2: u32 = 0;
    let mut y = 0;
    while y < H {
        // Filter 0 (None): s1 is unchanged, s2 += s1.
        out[pos] = 0;
        s2 = (s2 + s1) % 65521;
        pos += 1;
        let mut x = 0;
        while x < W {
            let px = pixel_at(x, y);
            let mut k = 0;
            while k < 4 {
                let b = px[k];
                out[pos] = b;
                s1 = (s1 + (b as u32)) % 65521;
                s2 = (s2 + s1) % 65521;
                pos += 1;
                k += 1;
            }
            x += 1;
        }
        y += 1;
    }

    let adler = ((s2 << 16) | s1).to_be_bytes();
    out[pos] = adler[0];
    out[pos + 1] = adler[1];
    out[pos + 2] = adler[2];
    out[pos + 3] = adler[3];
    pos += 4;

    let idat_crc = crc32_slice(&out, 37, pos).to_be_bytes();
    out[pos] = idat_crc[0];
    out[pos + 1] = idat_crc[1];
    out[pos + 2] = idat_crc[2];
    out[pos + 3] = idat_crc[3];
    pos += 4;

    // 4. IEND chunk (12 bytes)
    out[pos] = 0;
    out[pos + 1] = 0;
    out[pos + 2] = 0;
    out[pos + 3] = 0;
    out[pos + 4] = b'I';
    out[pos + 5] = b'E';
    out[pos + 6] = b'N';
    out[pos + 7] = b'D';
    let iend_crc = crc32_slice(&out, pos + 4, pos + 8).to_be_bytes();
    out[pos + 8] = iend_crc[0];
    out[pos + 9] = iend_crc[1];
    out[pos + 10] = iend_crc[2];
    out[pos + 11] = iend_crc[3];

    out
}

const ATLAS_PNG_DATA: [u8; PNG_LEN] = build_atlas_png();

/// Raw bytes of the embedded 64x16 RGBA PNG sprite sheet.
pub const ATLAS_PNG: &[u8] = &ATLAS_PNG_DATA;

/// Packed sprite atlas shared by desktop `linterna` and Super NES S-PPU Mode 1.
pub static ATLAS: Atlas = Atlas {
    pages: &[ATLAS_PNG],
    rects: &[
        AtlasRect::new(0, 0, 0, 16, 16),
        AtlasRect::new(0, 16, 0, 16, 16),
        AtlasRect::new(0, 32, 0, 8, 8),
        AtlasRect::new(0, 40, 0, 8, 8),
    ],
    sprites: &[
        AtlasSprite::new("knight", 0, 1),
        AtlasSprite::new("comet", 1, 1),
        AtlasSprite::new("bolt", 2, 1),
        AtlasSprite::new("spark", 3, 1),
    ],
};

pub const KNIGHT: SpriteId = SpriteId::new(&ATLAS, 0);
pub const COMET: SpriteId = SpriteId::new(&ATLAS, 1);
pub const BOLT: SpriteId = SpriteId::new(&ATLAS, 2);
pub const SPARK: SpriteId = SpriteId::new(&ATLAS, 3);
