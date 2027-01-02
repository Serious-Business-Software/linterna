//! 2bpp planar tile encoding, `DrawList` -> DMG PPU projection, APU event synthesis,
//! ABI wire format, and software 160x144 RGBA DMG PPU rendering.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::text::{Align, FontId};
use game::{Color, DrawItem, DrawList, Event, FillShape, Space, View};
use gameboy::apu::ApuState;
use gameboy::ppu::{
    ABI_BYTES, BG_MAP_LEN, MAX_OAM_SPRITES, OamSprite, PaletteKind, PpuState, SCREEN_HEIGHT,
    SCREEN_WIDTH, Shade, Tile2bpp, project_draw_list, render_rgba,
};

#[test]
fn tile_2bpp_planar_encoding_roundtrips_every_pixel_value() {
    let mut pixels = [[0u8; 8]; 8];
    for (y, row) in pixels.iter_mut().enumerate() {
        for (x, cell) in row.iter_mut().enumerate() {
            *cell = ((x + y) & 0b11) as u8;
        }
    }
    let tile = Tile2bpp::from_pixels(&pixels);
    assert_eq!(tile.as_bytes().len(), 16);
    for (y, row) in pixels.iter().enumerate() {
        for (x, &expected) in row.iter().enumerate() {
            assert_eq!(tile.pixel(x, y), expected);
        }
    }
}

#[test]
fn shade_quantizes_linterna_palette_from_lightest_to_darkest() {
    assert_eq!(Shade::from_color(Color::White), Some(Shade::Lightest));
    assert_eq!(Shade::from_color(Color::Yellow), Some(Shade::Lightest));
    assert_eq!(Shade::from_color(Color::Gray), Some(Shade::Light));
    assert_eq!(Shade::from_color(Color::Blue), Some(Shade::Dark));
    assert_eq!(Shade::from_color(Color::Dim), Some(Shade::Darkest));
    assert_eq!(Shade::from_color(Color::Black), Some(Shade::Darkest));
    assert_eq!(Shade::from_color(Color::Clear), None);
}

#[test]
fn draw_list_projects_background_text_and_oam_sprites_and_renders_160x144_rgba() {
    let mut list = DrawList::default();
    // Dark arena fill in background (160x144 native Game Boy screen space).
    list.push_in(
        Space::Screen,
        1,
        false,
        DrawItem::Fill {
            center: WorldPos::from_units(Fx::from_int(80), Fx::from_int(72)),
            half: Vec2Fx::new(Fx::from_int(80), Fx::from_int(72)),
            shape: FillShape::Rect,
            color: Color::Dim.rgba(),
            layer: -10,
        },
    );
    // HUD score text at top-left
    list.push_in(
        Space::Screen,
        2,
        false,
        DrawItem::Text {
            pos: WorldPos::from_units(Fx::from_int(8), Fx::from_int(8)),
            text: "SCORE 42".into(),
            font: FontId::DEFAULT,
            px: 8,
            color: Color::White,
            align: Align::Left,
            max_width: None,
            layer: 5,
        },
    );
    // Small bright player rect in world center -> hardware OAM sprite
    list.push(
        3,
        false,
        DrawItem::Rect {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half: Vec2Fx::new(Fx::from_int(4), Fx::from_int(4)),
            color: Color::White,
        },
    );
    // Small coin circle -> hardware OAM sprite
    list.push(
        4,
        false,
        DrawItem::Circle {
            center: WorldPos::from_units(Fx::from_int(24), Fx::ZERO),
            radius: Fx::from_int(4),
            color: Color::Yellow,
        },
    );

    let view = View {
        center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
        half_height: Fx::from_int((SCREEN_HEIGHT / 2) as i32),
    };
    let mut ppu = PpuState::new();
    project_draw_list(&list, view, Some(Color::Dim), &mut ppu);

    assert_eq!(ppu.bg_map.len(), BG_MAP_LEN);
    // "SCORE 42" stamped starting at col 1, row 1 (8px, 8px).
    let s_tile = ppu.bg_map[32 + 1];
    let four_tile = ppu.bg_map[32 + 7];
    assert_eq!(s_tile, b'S');
    assert_eq!(four_tile, b'4');
    assert_ne!(s_tile, ppu.bg_map[10 * 32 + 10]);

    // At least two active OAM sprites (player + coin) with non-zero Y/X hardware offsets.
    let active: Vec<OamSprite> = ppu.oam.iter().copied().filter(|s| s.is_visible()).collect();
    assert!(
        active.len() >= 2,
        "expected >= 2 OAM sprites, got {}",
        active.len()
    );
    assert!(active.len() <= MAX_OAM_SPRITES);

    // Render 160x144 RGBA in classic DMG olive green palette and verify bright player center vs dark background.
    let rgba = render_rgba(&ppu, PaletteKind::DmgGreen);
    assert_eq!(
        rgba.len(),
        usize::from(SCREEN_WIDTH) * usize::from(SCREEN_HEIGHT) * 4
    );

    let px = |x: usize, y: usize| -> [u8; 4] {
        let i = (y * usize::from(SCREEN_WIDTH) + x) * 4;
        [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]]
    };
    let bg_corner = px(4, 136);
    let player_center = px(80, 72);
    assert_ne!(
        player_center, bg_corner,
        "bright OAM player sprite must stand out over dark BG"
    );
    assert!(player_center[1] > bg_corner[1]);
}

#[test]
fn apu_synthesizes_coin_bounce_and_hazard_events_and_abi_roundtrips() {
    let mut ppu = PpuState::new();
    let events = [
        Event {
            kind: "coin",
            id: 0,
            value: 1,
        },
        Event {
            kind: "bounce",
            id: 1,
            value: 0,
        },
        Event {
            kind: "hit_hazard",
            id: 2,
            value: -1,
        },
    ];
    ppu.apu = ApuState::from_events(&events);
    assert!(ppu.apu.pulse1_triggered(), "coin triggers Pulse 1 sweep");
    assert!(ppu.apu.pulse2_triggered(), "bounce triggers Pulse 2 tone");
    assert!(ppu.apu.noise_triggered(), "hazard triggers Noise channel");

    let mut wire = vec![0u8; ABI_BYTES];
    ppu.write_abi(&mut wire);
    let decoded = PpuState::read_abi(&wire).expect("valid ABI buffer");
    assert_eq!(decoded.bgp, ppu.bgp);
    assert_eq!(decoded.obp0, ppu.obp0);
    assert_eq!(decoded.obp1, ppu.obp1);
    assert_eq!(decoded.scx, ppu.scx);
    assert_eq!(decoded.scy, ppu.scy);
    assert_eq!(decoded.bg_map, ppu.bg_map);
    assert_eq!(decoded.oam, ppu.oam);
    assert_eq!(decoded.apu, ppu.apu);
    assert_eq!(decoded.tiles().len(), ppu.tiles().len());
}
