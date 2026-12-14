//! Hard 2D cast shadows on the GPU: shadow-casting lights respect occluders, unshadowed lights
//! ignore them, caps degrade gracefully, and multi-camera composer passes shadow their viewports.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::render::{CameraDesc, CameraId, RenderPlan, Viewport};
use game::{Color, DrawItem, DrawList, OccluderShape, View};
use naga::back::{glsl, msl, spv};
use naga::valid::{Capabilities, ValidationFlags, Validator};
use render::capture::Capturer;
use render::compose::GameFrame;
use render::frame::MAX_SHADOW_LIGHTS;
use render::readback::RgbaImage;
use render::shadow::{LIGHT_SHADOWED_WGSL, SHADOW_MASK_WGSL};
use world::{Chunk, ChunkCoord, Tile, TileCoord, TileMap, draw_tile_occluders};

/// 320x180 with half_height 9: 10 pixels per world unit, origin at pixel (160, 90).
const SIZE: [u32; 2] = [320, 180];
const BLACK: [f64; 4] = [0.0, 0.0, 0.0, 1.0];

fn pos(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

fn vec2(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

fn px(wx: f32, wy: f32) -> (u32, u32) {
    ((160.0 + wx * 10.0) as u32, (90.0 - wy * 10.0) as u32)
}

fn floor() -> DrawList {
    let mut list = DrawList::default();
    list.push(
        1,
        false,
        DrawItem::Rect {
            center: pos(0, 0),
            half: vec2(20, 10),
            color: Color::White,
        },
    );
    list
}

fn capture(list: &DrawList, ambient: u8) -> RgbaImage {
    let view = View {
        center: pos(0, 0),
        half_height: Fx::from_int(9),
    };
    Capturer::new()
        .expect("gpu")
        .capture_with_ambient(list, &view, SIZE, BLACK, ambient)
        .unwrap()
}

fn pixel_at(image: &RgbaImage, wx: f32, wy: f32) -> [u8; 4] {
    let (x, y) = px(wx, wy);
    image.pixel(x, y)
}

#[test]
fn unshadowed_lights_ignore_occluders_and_match_plain_light() {
    let wall = DrawItem::Occluder {
        origin: pos(2, 0),
        shape: OccluderShape::Segments(vec![[vec2(0, -3), vec2(0, 3)]]),
    };

    let mut plain = floor();
    plain.push(2, false, wall.clone());
    plain.push(
        3,
        false,
        DrawItem::Light {
            center: pos(0, 0),
            radius: Fx::from_int(6),
            color: Color::White,
            intensity: 255,
        },
    );

    let mut ex_off = floor();
    ex_off.push(2, false, wall);
    ex_off.push(
        3,
        false,
        DrawItem::LightEx {
            center: pos(0, 0),
            radius: Fx::from_int(6),
            color: Color::White,
            intensity: 255,
            shadows: false,
        },
    );

    let img_plain = capture(&plain, 0);
    let img_ex = capture(&ex_off, 0);
    assert_eq!(img_plain.pixels, img_ex.pixels);
    let behind = pixel_at(&img_ex, 4.0, 0.0);
    assert!(
        behind[0] > 120,
        "unshadowed light passes through wall: {behind:?}"
    );
}

#[test]
fn shadow_light_is_dark_behind_wall_and_lit_in_front_and_beside() {
    let mut list = floor();
    list.push(
        2,
        false,
        DrawItem::Occluder {
            origin: pos(2, 0),
            shape: OccluderShape::Segments(vec![[vec2(0, -2), vec2(0, 2)]]),
        },
    );
    list.push(
        3,
        false,
        DrawItem::LightEx {
            center: pos(0, 0),
            radius: Fx::from_int(6),
            color: Color::White,
            intensity: 255,
            shadows: true,
        },
    );

    let image = capture(&list, 0);
    let in_front = pixel_at(&image, 1.0, 0.0);
    let behind = pixel_at(&image, 4.0, 0.0);
    let beside_above = pixel_at(&image, 1.5, 4.0);
    let opposite = pixel_at(&image, -4.0, 0.0);
    let outside = pixel_at(&image, 7.0, 0.0);

    assert!(
        in_front[0] > 220,
        "in front of wall should be brightly lit: {in_front:?}"
    );
    assert!(
        behind[0] <= 2,
        "behind wall should be in shadow: {behind:?}"
    );
    assert!(
        beside_above[0] > 100,
        "beside wall should be lit: {beside_above:?}"
    );
    assert!(
        opposite[0] > 100,
        "opposite side should be lit: {opposite:?}"
    );
    assert!(
        outside[0] <= 2,
        "outside radius should be dark: {outside:?}"
    );
}

#[test]
fn convex_polygon_occluder_casts_shadows_regardless_of_winding() {
    let ccw = OccluderShape::rect(vec2(1, 1));
    let OccluderShape::Polygon(mut rev) = ccw.clone() else {
        unreachable!();
    };
    rev.reverse();
    let cw = OccluderShape::Polygon(rev);

    let render_shape = |shape| {
        let mut list = floor();
        list.push(
            2,
            false,
            DrawItem::Occluder {
                origin: pos(3, 0),
                shape,
            },
        );
        list.push(
            3,
            false,
            DrawItem::LightEx {
                center: pos(0, 0),
                radius: Fx::from_int(7),
                color: Color::White,
                intensity: 255,
                shadows: true,
            },
        );
        capture(&list, 0)
    };

    let img_ccw = render_shape(ccw);
    let img_cw = render_shape(cw);
    assert_eq!(img_ccw.pixels, img_cw.pixels);

    assert!(pixel_at(&img_ccw, 1.0, 0.0)[0] > 220);
    assert!(pixel_at(&img_ccw, 5.0, 0.0)[0] <= 2);
    assert!(pixel_at(&img_ccw, 2.0, 3.5)[0] > 100);
}

#[test]
fn near_wall_light_casts_shadow_without_chord_leakage() {
    let mut list = floor();
    // Long horizontal wall just 0.25 units above the light (near 180-degree subtended angle).
    list.push(
        2,
        false,
        DrawItem::Occluder {
            origin: WorldPos::from_units(Fx::ZERO, Fx::ratio(1, 4)),
            shape: OccluderShape::Segments(vec![[vec2(-10, 0), vec2(10, 0)]]),
        },
    );
    list.push(
        3,
        false,
        DrawItem::LightEx {
            center: pos(0, 0),
            radius: Fx::from_int(8),
            color: Color::White,
            intensity: 255,
            shadows: true,
        },
    );

    let image = capture(&list, 0);
    assert!(
        pixel_at(&image, 0.0, -2.0)[0] > 220,
        "in front of wall must be lit"
    );
    for (wx, wy) in [(0.0, 1.0), (0.0, 3.0), (0.0, 5.0), (-3.0, 2.0), (3.0, 2.0)] {
        let p = pixel_at(&image, wx, wy);
        assert!(
            p[0] <= 2,
            "behind near wall at ({wx}, {wy}) leaked light: {p:?}"
        );
    }
}

#[test]
fn tile_room_occluders_keep_torch_light_inside_walls() {
    fn generate(_: u32, _: ChunkCoord) -> Chunk {
        Chunk::filled(Tile::EMPTY)
    }
    let mut map = TileMap::new(1, 1, generate);
    let wall = Tile {
        id: 1,
        solid: true,
        opaque: true,
    };
    for y in -3..=3 {
        for x in -3..=3 {
            if x == -3 || x == 3 || y == -3 || y == 3 {
                map.set(TileCoord { x, y }, wall);
            }
        }
    }

    let mut list = floor();
    draw_tile_occluders(
        &map,
        TileCoord { x: -3, y: -3 },
        TileCoord { x: 3, y: 3 },
        2,
        &mut list,
    )
    .unwrap();
    list.push(
        3,
        false,
        DrawItem::LightEx {
            center: WorldPos::from_units(Fx::ratio(1, 2), Fx::ratio(1, 2)),
            radius: Fx::from_int(8),
            color: Color::White,
            intensity: 255,
            shadows: true,
        },
    );

    let image = capture(&list, 0);
    assert!(
        pixel_at(&image, 1.5, 0.5)[0] > 220,
        "inside room must be lit"
    );
    for (wx, wy) in [(5.0, 0.5), (-5.0, 0.5), (0.5, 5.0), (0.5, -5.0)] {
        let p = pixel_at(&image, wx, wy);
        assert!(
            p[0] <= 2,
            "outside tile room at ({wx}, {wy}) should be dark: {p:?}"
        );
    }
}

#[test]
fn multiple_shadow_lights_cast_independent_shadows() {
    let mut list = floor();
    list.push(
        2,
        false,
        DrawItem::Occluder {
            origin: pos(0, 0),
            shape: OccluderShape::Segments(vec![[vec2(0, -6), vec2(0, 6)]]),
        },
    );
    list.push(
        3,
        false,
        DrawItem::LightEx {
            center: pos(-2, 0),
            radius: Fx::from_int(6),
            color: Color::Red,
            intensity: 255,
            shadows: true,
        },
    );
    list.push(
        4,
        false,
        DrawItem::LightEx {
            center: pos(2, 0),
            radius: Fx::from_int(6),
            color: Color::Blue,
            intensity: 255,
            shadows: true,
        },
    );

    let image = capture(&list, 0);
    let left = pixel_at(&image, -2.0, 0.0);
    let right = pixel_at(&image, 2.0, 0.0);
    assert!(
        left[0] > 200 && left[2] < 80,
        "left side should be red only: {left:?}"
    );
    assert!(
        right[2] > 200 && right[0] < 90,
        "right side should be blue only: {right:?}"
    );
}

#[test]
fn extra_shadow_lights_past_cap_render_without_shadows() {
    let mut list = floor();
    list.push(
        2,
        false,
        DrawItem::Occluder {
            origin: pos(0, 0),
            shape: OccluderShape::Segments(vec![[vec2(0, -6), vec2(0, 6)]]),
        },
    );
    // Fill the shadow-light cap with small lights on the far left, each with an edge in reach so it uses a slot.
    list.push(
        3,
        false,
        DrawItem::Occluder {
            origin: pos(-12, 0),
            shape: OccluderShape::Segments(vec![[
                Vec2Fx::new(Fx::ratio(1, 2), Fx::from_int(-1)),
                Vec2Fx::new(Fx::ratio(1, 2), Fx::from_int(1)),
            ]]),
        },
    );
    for i in 0..MAX_SHADOW_LIGHTS {
        list.push(
            10 + i as u32,
            false,
            DrawItem::LightEx {
                center: pos(-12, 0),
                radius: Fx::from_int(1),
                color: Color::White,
                intensity: 32,
                shadows: true,
            },
        );
    }
    // One extra shadow light past the cap: must render unshadowed rather than failing or vanishing.
    list.push(
        100,
        false,
        DrawItem::LightEx {
            center: pos(-2, 0),
            radius: Fx::from_int(6),
            color: Color::White,
            intensity: 255,
            shadows: true,
        },
    );

    let image = capture(&list, 0);
    let behind = pixel_at(&image, 2.0, 0.0);
    assert!(
        behind[0] > 100,
        "extra light past MAX_SHADOW_LIGHTS should render without shadows: {behind:?}"
    );
}

#[test]
fn composer_shadow_lights_work_in_split_viewport() {
    let view = View {
        center: pos(0, 0),
        half_height: Fx::from_int(9),
    };
    let mut plan = RenderPlan::default();
    plan.camera(
        CameraId(0),
        CameraDesc::new(view)
            .viewport(Viewport::LEFT_HALF)
            .ambient(0),
    );

    let mut list = floor();
    list.push(
        2,
        false,
        DrawItem::Occluder {
            origin: pos(2, 0),
            shape: OccluderShape::Segments(vec![[vec2(0, -3), vec2(0, 3)]]),
        },
    );
    list.push(
        3,
        false,
        DrawItem::LightEx {
            center: pos(0, 0),
            radius: Fx::from_int(6),
            color: Color::White,
            intensity: 255,
            shadows: true,
        },
    );

    let frame = GameFrame::still(&list, &plan, view, Some(Color::Black), 0, 1, 60);
    let mut capturer = Capturer::new().expect("gpu");
    let (image, report) = capturer.capture_frame(&frame, SIZE).unwrap();
    assert!(report.warnings.is_empty(), "{:?}", report.warnings);

    // Left half is 160x180, half_height 9 -> 10 px/unit horizontally (aspect clamped to 16/9 -> 5 px/unit!).
    // Center of left half is pixel (80, 90); 1 unit right is +5 px (85, 90), 4 units right is +20 px (100, 90).
    let in_front = image.pixel(85, 90);
    let behind = image.pixel(100, 90);
    assert!(
        in_front[0] > 200,
        "in front of wall in viewport should be lit: {in_front:?}"
    );
    assert!(
        behind[0] <= 2,
        "behind wall in viewport should be shadowed: {behind:?}"
    );
}

#[test]
fn shadow_shaders_translate_to_webgl2_msl_and_spirv() {
    for (name, wgsl) in [
        ("shadow_mask", SHADOW_MASK_WGSL),
        ("light_shadowed", LIGHT_SHADOWED_WGSL),
    ] {
        let module = naga::front::wgsl::parse_str(wgsl).unwrap();
        let info = Validator::new(ValidationFlags::all(), Capabilities::empty())
            .validate(&module)
            .unwrap();
        let glsl_opts = glsl::Options {
            version: glsl::Version::Embedded {
                version: 300,
                is_webgl: true,
            },
            ..glsl::Options::default()
        };
        for ep in &module.entry_points {
            let pipe = glsl::PipelineOptions {
                shader_stage: ep.stage,
                entry_point: ep.name.clone(),
                multiview: None,
            };
            let mut out = String::new();
            glsl::Writer::new(
                &mut out,
                &module,
                &info,
                &glsl_opts,
                &pipe,
                Default::default(),
            )
            .and_then(|mut w| w.write())
            .unwrap_or_else(|e| panic!("{name} {} GLSL ES 3.00: {e}", ep.name));
        }
        let msl_opts = msl::Options {
            lang_version: (2, 1),
            ..msl::Options::default()
        };
        msl::write_string(&module, &info, &msl_opts, &msl::PipelineOptions::default())
            .unwrap_or_else(|e| panic!("{name} MSL: {e}"));
        let spv_opts = spv::Options {
            lang_version: (1, 0),
            ..spv::Options::default()
        };
        spv::write_vec(&module, &info, &spv_opts, None)
            .unwrap_or_else(|e| panic!("{name} SPIR-V: {e}"));
    }
}
