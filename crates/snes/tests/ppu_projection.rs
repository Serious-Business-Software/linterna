//! TDD tests for S-PPU Mode 1 hardware projection (`PpuFrame`, `Projector`) and RGBA rendering.

use fixed::{Angle, Fx, Vec2Fx, WorldPos};
use game::text::{Align, FontId};
use game::{
    Atlas, AtlasRect, AtlasSprite, Color, DrawItem, DrawList, FillShape, Rgba, Space, SpriteId,
    TextEffect, View,
};
use snes::ppu::{
    OAM_BYTES, PpuFrame, Projector, SCREEN_HEIGHT, SCREEN_WIDTH, bgr555_to_rgb, decode_tile_2bpp,
    decode_tile_4bpp, encode_tile_2bpp, encode_tile_4bpp, rgb_to_bgr555, unpack_oam_entry,
};
use snes::render::render_rgba;

#[test]
fn bgr555_conversion_packs_exact_15_bit_snes_color_words() {
    // SNES CGRAM word format: 0bbbbbgggggrrrrr
    assert_eq!(rgb_to_bgr555(0, 0, 0), 0x0000);
    assert_eq!(rgb_to_bgr555(255, 0, 0), 0x001F);
    assert_eq!(rgb_to_bgr555(0, 255, 0), 0x03E0);
    assert_eq!(rgb_to_bgr555(0, 0, 255), 0x7C00);
    assert_eq!(rgb_to_bgr555(255, 255, 255), 0x7FFF);

    assert_eq!(bgr555_to_rgb(0x0000), [0, 0, 0]);
    assert_eq!(bgr555_to_rgb(0x001F), [255, 0, 0]);
    assert_eq!(bgr555_to_rgb(0x03E0), [0, 255, 0]);
    assert_eq!(bgr555_to_rgb(0x7C00), [0, 0, 255]);
    assert_eq!(bgr555_to_rgb(0x7FFF), [255, 255, 255]);
}

#[test]
fn planar_2bpp_and_4bpp_tiles_round_trip_every_pixel_exactly() {
    let mut pixels_2bpp = [0u8; 64];
    let mut pixels_4bpp = [0u8; 64];
    for y in 0..8 {
        for x in 0..8 {
            let idx = y * 8 + x;
            pixels_2bpp[idx] = ((x + y * 3) & 0x03) as u8;
            pixels_4bpp[idx] = ((x * 5 + y * 3) & 0x0F) as u8;
        }
    }
    let tile2 = encode_tile_2bpp(&pixels_2bpp);
    assert_eq!(tile2.len(), 16);
    assert_eq!(decode_tile_2bpp(&tile2), pixels_2bpp);

    let tile4 = encode_tile_4bpp(&pixels_4bpp);
    assert_eq!(tile4.len(), 32);
    assert_eq!(decode_tile_4bpp(&tile4), pixels_4bpp);
}

#[test]
fn oam_table_packs_512b_low_and_32b_high_with_signed_9bit_x_and_size_bits() {
    let mut frame = PpuFrame::new();
    assert_eq!(frame.oam_bytes().len(), OAM_BYTES);
    assert_eq!(OAM_BYTES, 544);

    // Sprite 0: negative X (-12 -> 9-bit 0x1F4: low=0xF4, x_bit8=1), Y=40, tile=0x104, pal=3, prio=2, hflip=true, 16x16 large!
    frame.set_oam(0, -12, 40, 0x0104, 3, 2, true, false, true);
    // Sprite 5 (in second high-table byte, shift 2): X=180, Y=100, tile=0x0022, pal=1, prio=3, 8x8 small!
    frame.set_oam(5, 180, 100, 0x0022, 1, 3, false, true, false);

    let s0 = unpack_oam_entry(frame.oam_bytes(), 0);
    assert_eq!(s0.x, -12);
    assert_eq!(s0.y, 40);
    assert_eq!(s0.tile, 0x0104);
    assert_eq!(s0.palette, 3);
    assert_eq!(s0.priority, 2);
    assert!(s0.hflip);
    assert!(!s0.vflip);
    assert!(s0.large);

    let s5 = unpack_oam_entry(frame.oam_bytes(), 5);
    assert_eq!(s5.x, 180);
    assert_eq!(s5.y, 100);
    assert_eq!(s5.tile, 0x0022);
    assert_eq!(s5.palette, 1);
    assert_eq!(s5.priority, 3);
    assert!(!s5.hflip);
    assert!(s5.vflip);
    assert!(!s5.large);

    // Check raw high-table bits directly:
    // Sprite 0 is bits 1..0 of oam[512]: x_bit8=1, large=1 -> 0b11 = 3.
    assert_eq!(frame.oam_bytes()[512] & 0b11, 0b11);
    // Sprite 5 is bits 3..2 of oam[513]: x_bit8=0, large=0 -> 0b00 = 0.
    assert_eq!(frame.oam_bytes()[513] & 0b1100, 0b0000);
}

fn make_test_png_8x8() -> Vec<u8> {
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, 8, 8);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().unwrap();
        let mut rgba = [0u8; 8 * 8 * 4];
        for y in 0..8 {
            for x in 0..8 {
                let at = (y * 8 + x) * 4;
                // Cyan cross on opaque Gold square with transparent corners.
                if (x == 0 || x == 7) && (y == 0 || y == 7) {
                    rgba[at..at + 4].copy_from_slice(&[0, 0, 0, 0]);
                } else if x == 3 || x == 4 || y == 3 || y == 4 {
                    rgba[at..at + 4].copy_from_slice(&[0, 248, 248, 255]);
                } else {
                    rgba[at..at + 4].copy_from_slice(&[248, 200, 0, 255]);
                }
            }
        }
        writer.write_image_data(&rgba).unwrap();
    }
    bytes
}

#[test]
fn projector_converts_bg_fills_hud_text_numbers_shapes_and_sprites_and_renders_rgba() {
    let png_data: &'static [u8] = Box::leak(make_test_png_8x8().into_boxed_slice());
    let pages: &'static [&'static [u8]] = Box::leak(Box::new([png_data]));
    let rects: &'static [AtlasRect] = Box::leak(Box::new([AtlasRect::new(0, 0, 0, 8, 8)]));
    let sprites: &'static [AtlasSprite] = Box::leak(Box::new([AtlasSprite::new("ship", 0, 1)]));
    let atlas: &'static Atlas = Box::leak(Box::new(Atlas {
        pages,
        rects,
        sprites,
    }));
    let ship = SpriteId::new(atlas, 0);

    let mut list = DrawList::default();
    // 1. Background 64x32 Blue rectangle on BG1 at top-left (32, 80) .. (96, 112).
    list.push_in(
        Space::Screen,
        1,
        false,
        DrawItem::Fill {
            center: WorldPos::from_units(Fx::from_int(64), Fx::from_int(96)),
            half: Vec2Fx::new(Fx::from_int(32), Fx::from_int(16)),
            shape: FillShape::Rect,
            color: Rgba::rgb(0, 64, 200),
            layer: -2,
        },
    );
    // 2. Hardware OAM Sprite at center (140, 100) (8x8 -> 136..144, 96..104).
    list.push_in(
        Space::Screen,
        2,
        false,
        DrawItem::Sprite {
            center: WorldPos::from_units(Fx::from_int(140), Fx::from_int(100)),
            half: Vec2Fx::new(Fx::from_int(4), Fx::from_int(4)),
            sprite: ship,
            frame: 0,
            flip_x: false,
            tint: Color::White,
            layer: 1,
        },
    );
    // 3. Circle + RectEx actor shapes (projected onto OAM sprites).
    list.push_in(
        Space::Screen,
        3,
        false,
        DrawItem::Circle {
            center: WorldPos::from_units(Fx::from_int(200), Fx::from_int(140)),
            radius: Fx::from_int(6),
            color: Color::Red,
        },
    );
    list.push_in(
        Space::Screen,
        4,
        false,
        DrawItem::RectEx {
            center: WorldPos::from_units(Fx::from_int(40), Fx::from_int(160)),
            half: Vec2Fx::new(Fx::from_int(4), Fx::from_int(4)),
            angle: Angle::ZERO,
            scale: Vec2Fx::new(Fx::ONE, Fx::ONE),
            color: Color::Green,
        },
    );
    // 4. Partially off-screen left sprite at X = -2 (center X = 2, half = 4 -> left = -2, negative X in OAM high table!).
    list.push_in(
        Space::Screen,
        5,
        false,
        DrawItem::Rect {
            center: WorldPos::from_units(Fx::from_int(2), Fx::from_int(190)),
            half: Vec2Fx::new(Fx::from_int(4), Fx::from_int(4)),
            color: Color::Yellow,
        },
    );
    // 5. BG3 HUD Text & Number at top of screen with priority bit set.
    list.push_in(
        Space::Screen,
        6,
        false,
        DrawItem::StyledText {
            pos: WorldPos::from_units(Fx::from_int(8), Fx::from_int(8)),
            text: String::from("SCORE"),
            font: FontId::DEFAULT,
            px: 8,
            color: Color::White,
            align: Align::Left,
            max_width: None,
            layer: 10,
            effect: TextEffect::Shadow {
                color: Color::Black,
                offset: [1, 1],
            },
        },
    );
    list.push_in(
        Space::Screen,
        7,
        false,
        DrawItem::Number {
            pos: WorldPos::from_units(Fx::from_int(88), Fx::from_int(12)),
            value: 420,
            digit_height: Fx::from_int(8),
            color: Color::Yellow,
        },
    );

    let mut projector = Projector::new([SCREEN_WIDTH, SCREEN_HEIGHT]);
    let view = View {
        center: WorldPos::from_units(Fx::from_int(128), Fx::from_int(112)),
        half_height: Fx::from_int(112),
    };
    let frame = projector.project(&list, &view, Some(Color::Rgba(Rgba::rgb(8, 8, 24))));

    // Verify BG3 HUD tilemap has non-zero high-priority (bit 13 = 0x2000) character entries on row 1 (y=8..16).
    let bg3_score_s = frame.bg3_entry(1, 1);
    assert_ne!(bg3_score_s & 0x03FF, 0, "BG3 row 1 col 1 holds 'S' glyph");
    assert_ne!(
        bg3_score_s & 0x2000,
        0,
        "BG3 HUD entry sets priority bit 13"
    );

    // Verify OAM contains our negative-X sprite (`x == -2`).
    let has_neg_x = (0..128)
        .map(|i| unpack_oam_entry(frame.oam_bytes(), i))
        .any(|e| e.x == -2 && e.y < 224);
    assert!(
        has_neg_x,
        "OAM encodes negative X (-2) using high-table bit 8"
    );

    // Render full 256x224 Mode 1 RGBA frame and verify pixels at each hardware layer!
    let rgba = render_rgba(frame);
    assert_eq!(
        rgba.len(),
        (SCREEN_WIDTH as usize) * (SCREEN_HEIGHT as usize) * 4
    );

    let pixel = |x: usize, y: usize| -> [u8; 4] {
        let i = (y * (SCREEN_WIDTH as usize) + x) * 4;
        [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]]
    };

    // Backdrop at untouched corner (250, 220): dark navy ~(8, 8, 24).
    let bg = pixel(250, 220);
    assert_eq!(bg[3], 255);
    assert!(bg[2] > bg[0], "backdrop keeps blue tint: {bg:?}");

    // BG1 Blue rectangle interior at (64, 96): strong blue.
    let rect_px = pixel(64, 96);
    assert!(
        rect_px[2] > 180 && rect_px[0] < 20,
        "BG1 blue rect: {rect_px:?}"
    );

    // OAM Ship sprite center at (140, 100): Cyan cross (0, ~248, ~248).
    let ship_px = pixel(140, 100);
    assert!(
        ship_px[1] > 200 && ship_px[2] > 200 && ship_px[0] < 32,
        "OAM ship cyan center: {ship_px:?}"
    );

    // OAM Red circle center at (200, 140): strong red.
    let circle_px = pixel(200, 140);
    assert!(
        circle_px[0] > 180 && circle_px[2] < 90,
        "OAM red circle: {circle_px:?}"
    );

    // Negative-X sprite visible pixels at x=2, y=190: bright yellow.
    let neg_px = pixel(2, 190);
    assert!(
        neg_px[0] > 200 && neg_px[1] > 180 && neg_px[2] < 100,
        "negative-X OAM sprite visible half: {neg_px:?}"
    );

    // BG3 HUD "SCORE" glyph region (8..48, 8..16) has bright white foreground pixels!
    let mut white_hud_pixels = 0;
    for y in 8..16 {
        for x in 8..48 {
            let p = pixel(x, y);
            if p[0] > 220 && p[1] > 220 && p[2] > 220 {
                white_hud_pixels += 1;
            }
        }
    }
    assert!(
        white_hud_pixels >= 20,
        "BG3 2bpp font drew crisp white HUD letters ({white_hud_pixels} pixels)"
    );
}
