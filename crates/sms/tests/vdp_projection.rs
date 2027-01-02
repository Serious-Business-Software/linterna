//! Sega Master System Mode-4 VDP (`256 x 192`) CRAM palette, 4bpp planar tiles, Name Table, SAT (`0xD0` guard), and RGBA render tests.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::text::{Align, FontId};
use game::{Color, DrawItem, DrawList, FillShape, Rgba, Space, View};
use sms::Projector;
use sms::vdp::{
    NAME_TABLE_WORDS, SAT_TERMINATOR, SCREEN_HEIGHT, SCREEN_WIDTH, VdpFrame, cram_to_rgb,
    decode_tile_pixel, encode_tile, render_rgba, rgb_to_cram, sanitize_sat_y,
};

#[test]
fn six_bit_cram_color_quantization_and_expansion_match_sega_master_system_hardware() {
    // --BBGGRR: Red bits 0..1, Green bits 2..3, Blue bits 4..5.
    assert_eq!(rgb_to_cram(255, 0, 0), 0x03);
    assert_eq!(rgb_to_cram(0, 255, 0), 0x0C);
    assert_eq!(rgb_to_cram(0, 0, 255), 0x30);
    assert_eq!(rgb_to_cram(255, 255, 255), 0x3F);
    assert_eq!(rgb_to_cram(0, 85, 170), (1 << 2) | (2 << 4));

    for code in 0..64u8 {
        let [r, g, b] = cram_to_rgb(code);
        assert_eq!(rgb_to_cram(r, g, b), code);
    }
}

#[test]
fn planar_4bpp_interleaved_tile_encoding_round_trips_every_pixel() {
    let mut pixels = [[0u8; 8]; 8];
    for (y, row) in pixels.iter_mut().enumerate() {
        for (x, dst) in row.iter_mut().enumerate() {
            *dst = ((x + y * 3) & 0x0F) as u8;
        }
    }
    let tile = encode_tile(&pixels);
    assert_eq!(tile.len(), 32);
    for (y, row) in pixels.iter().enumerate() {
        for (x, &expected) in row.iter().enumerate() {
            assert_eq!(decode_tile_pixel(&tile, x, y), expected);
        }
    }
}

#[test]
fn sat_y_terminator_places_0xd0_and_shifts_live_y_208_by_one_pixel() {
    assert_eq!(SAT_TERMINATOR, 0xD0);
    assert_ne!(sanitize_sat_y(0xD0), 0xD0);
    assert_eq!(sanitize_sat_y(0xD0).abs_diff(0xD0), 1);
    assert_eq!(sanitize_sat_y(100), 100);

    let mut frame = VdpFrame::new();
    let tile_idx = frame.push_solid_tile(1);
    frame.cram[17] = rgb_to_cram(255, 0, 0);
    assert!(frame.push_sprite(40, 0xD0, tile_idx));
    frame.finalize_sat();

    assert_ne!(
        frame.sat_y[0], 0xD0,
        "live sprite at Y=208 must never be 0xD0"
    );
    assert_eq!(frame.sat_y[0].abs_diff(0xD0), 1);
    assert_eq!(
        frame.sat_y[1], 0xD0,
        "first unused SAT slot must be 0xD0 terminator"
    );
    assert_eq!(frame.sat_xn[0], 40);
    assert_eq!(frame.sat_xn[1], tile_idx);
}

#[test]
fn projector_maps_background_hud_text_to_name_table_and_actors_to_hardware_sat() {
    let mut list = DrawList::default();
    // Large background banner -> Name Table BG tiles.
    list.push_in(
        Space::Screen,
        1,
        true,
        DrawItem::Fill {
            center: WorldPos::from_units(Fx::from_int(128), Fx::from_int(8)),
            half: Vec2Fx::new(Fx::from_int(128), Fx::from_int(8)),
            shape: FillShape::Rect,
            color: Rgba::rgb(0, 0, 85),
            layer: 0,
        },
    );
    // Score text in HUD -> Name Table character tiles.
    list.push_in(
        Space::Screen,
        2,
        true,
        DrawItem::Text {
            pos: WorldPos::from_units(Fx::from_int(8), Fx::from_int(4)),
            text: String::from("SCORE 0120"),
            font: FontId::DEFAULT,
            px: 8,
            color: Color::Yellow,
            align: Align::Left,
            max_width: None,
            layer: 1,
        },
    );
    // Small 8x8 hero rect at (64, 96) -> Hardware SAT sprite!
    list.push_in(
        Space::Screen,
        3,
        false,
        DrawItem::Rect {
            center: WorldPos::from_units(Fx::from_int(68), Fx::from_int(100)),
            half: Vec2Fx::new(Fx::from_int(4), Fx::from_int(4)),
            color: Color::Red,
        },
    );

    let view = View {
        center: WorldPos::default(),
        half_height: Fx::from_int(96),
    };
    let mut projector = Projector::new();
    let frame = projector.project(
        &list,
        [SCREEN_WIDTH as u16, SCREEN_HEIGHT as u16],
        &view,
        Some(Color::Rgba(Rgba::rgb(0, 85, 170))),
    );

    assert_eq!(frame.name_table.len(), NAME_TABLE_WORDS);
    // SAT slot 0 holds our 8x8 red hero at (64, 96), and slot 1 holds the 0xD0 terminator.
    assert_eq!(frame.sat_xn[0], 64);
    assert_eq!(frame.sat_y[0], 96);
    assert_eq!(frame.sat_y[1], 0xD0);

    // Name Table row 0/1 has non-zero HUD and glyph tiles where "SCORE 0120" sits.
    let hud_non_zero = frame.name_table[0..64]
        .iter()
        .filter(|&&w| (w & 0x01FF) != 0)
        .count();
    assert!(
        hud_non_zero >= 10,
        "expected HUD & text tiles in Name Table, got {hud_non_zero}"
    );

    // Render full Mode-4 256x192 RGBA image and verify backdrop, HUD, and red hero pixels!
    let rgba = render_rgba(frame);
    assert_eq!(rgba.len(), SCREEN_WIDTH * SCREEN_HEIGHT * 4);
    let px = |x: usize, y: usize| -> [u8; 4] {
        let i = (y * SCREEN_WIDTH + x) * 4;
        [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]]
    };
    // Backdrop pixel at (200, 150) is Sega Blue (0, 85, 170, 255).
    assert_eq!(px(200, 150), [0, 85, 170, 255]);
    // Hero pixel at (66, 98) is quantized Red (255, 0, 0, 255).
    assert_eq!(px(66, 98), [255, 0, 0, 255]);
}
