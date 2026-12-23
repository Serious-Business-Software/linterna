#![cfg(feature = "d3")]

use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, Light3dKind, Material3d, Pose3d, Primitive3d, Projection3d,
};
use game::render::{RenderPlan, Viewport};
use game::text::{Align, FontId};
use game::{Color, DrawItem, DrawList, Space, View};
use render::capture::{CapturePass3d, Capturer, draw_id_to_rgb};
use render::compose::GameFrame;
use render::d3::AOV_3D_WGSL;
use render::shader::portable_violations;

fn cam_at_origin() -> Camera3d {
    Camera3d {
        eye: WorldPos3::default(),
        orientation: QuatFx::IDENTITY,
        projection: Projection3d::Perspective {
            fov_y: Angle::from_degrees(45),
            near: Fx::from_int(1) / Fx::from_int(10),
            far: Fx::from_int(100),
        },
        viewport: Viewport::FULL,
    }
}

fn box_item(pos: WorldPos3, color: Color) -> DrawItem3d {
    DrawItem3d::Primitive {
        pose: Pose3d {
            pos,
            rot: QuatFx::IDENTITY,
        },
        scale: Vec3Fx::ONE,
        shape: Primitive3d::Box,
        material: Material3d::pbr(color),
        cast_shadows: false,
    }
}

fn scene_one_box() -> DrawList3d {
    let mut l = DrawList3d::new();
    l.set_camera(cam_at_origin());
    l.push(
        1,
        DrawItem3d::Light {
            kind: Light3dKind::Directional {
                direction: Vec3Fx::new(Fx::ZERO, Fx::from_int(-1), Fx::from_int(-1)),
            },
            color: Color::White,
            intensity: Fx::from_int(3),
            shadows: false,
        },
    );
    let p = WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx(-4 * 65536 - 32768));
    l.push(42, box_item(p, Color::Red));
    l
}

#[test]
fn empty_3d_list_keeps_2d_capture_byte_identical() {
    let mut cap = Capturer::new().expect("headless gpu");
    let mut l2 = DrawList::default();
    l2.push(
        1,
        false,
        DrawItem::Rect {
            center: WorldPos::default(),
            half: fixed::Vec2Fx::new(Fx::from_int(3), Fx::from_int(2)),
            color: Color::Green,
        },
    );
    l2.push_in(
        Space::Screen,
        2,
        false,
        DrawItem::Rect {
            center: WorldPos::from_units(Fx::from_int(160), Fx::from_int(80)),
            half: fixed::Vec2Fx::new(Fx::from_int(60), Fx::from_int(24)),
            color: Color::Cyan,
        },
    );
    let view = View {
        center: WorldPos::default(),
        half_height: Fx::from_int(10),
    };
    let a = cap.capture(&l2, &view, [320, 180]).expect("2d");
    let b = cap
        .capture_3d(&DrawList3d::EMPTY, &l2, [320, 180])
        .expect("empty 3d");
    assert_eq!(a.pixels, b.pixels);
    let plan = RenderPlan::default();
    let empty = DrawList3d::EMPTY;
    let f2 = GameFrame::still(&l2, &plan, view, None, 160, 0, 60);
    let f3 = GameFrame::still_3d(&l2, &empty, &plan, view, None, 160, 0, 60);
    assert_eq!(
        cap.capture_frame(&f2, [320, 180]).expect("f2").0.pixels,
        cap.capture_frame(&f3, [320, 180]).expect("f3").0.pixels
    );
}

#[test]
fn hud_load_composition_and_all_diagnostic_aovs() {
    assert!(
        portable_violations(AOV_3D_WGSL).is_empty(),
        "AOV WGSL violations: {:?}",
        portable_violations(AOV_3D_WGSL)
    );

    let mut cap = Capturer::new().expect("headless gpu");
    let size = [320, 180];
    let l3 = scene_one_box();
    let plan = RenderPlan::default();
    let view = View {
        center: WorldPos::default(),
        half_height: Fx::from_int(10),
    };

    let ref_3d = cap
        .capture_frame(
            &GameFrame::still_3d(&DrawList::default(), &l3, &plan, view, None, 255, 0, 60),
            size,
        )
        .expect("ref 3d")
        .0;

    let mut hud = DrawList::default();
    hud.push_in(
        Space::Screen,
        10,
        false,
        DrawItem::Rect {
            center: WorldPos::from_units(Fx::from_int(160), Fx::from_int(96)),
            half: fixed::Vec2Fx::new(Fx::from_int(120), Fx::from_int(56)),
            color: Color::Cyan,
        },
    );
    hud.push_in(
        Space::Screen,
        11,
        false,
        DrawItem::Text {
            pos: WorldPos::from_units(Fx::from_int(100), Fx::from_int(76)),
            text: "HUD".into(),
            font: FontId::DEFAULT,
            px: 32,
            color: Color::White,
            align: Align::Left,
            max_width: None,
            layer: 1,
        },
    );
    let combined = cap
        .capture_frame(
            &GameFrame::still_3d(&hud, &l3, &plan, view, None, 64, 0, 60),
            size,
        )
        .expect("hud over 3d")
        .0;

    let px = |img: &render::readback::RgbaImage, x: usize, y: usize| -> [u8; 4] {
        let i = (y * img.width as usize + x) * 4;
        [
            img.pixels[i],
            img.pixels[i + 1],
            img.pixels[i + 2],
            img.pixels[i + 3],
        ]
    };

    // 3D center box pixel is not cleared or darkened by ambient = 64.
    assert_eq!(px(&combined, 160, 90), px(&ref_3d, 160, 90));
    assert!(px(&combined, 160, 90)[0] > 120);
    // Top-left HUD rectangle and text label render cleanly over 3D background.
    let corner_hud = px(&combined, 20, 20);
    assert!(corner_hud[1] > 150 && corner_hud[2] > 150 && corner_hud[0] < 90);
    let mut white_text_px = 0;
    for y in 16..34 {
        for x in 20..70 {
            let p = px(&combined, x, y);
            if p[0] > 220 && p[1] > 220 && p[2] > 220 {
                white_text_px += 1;
            }
        }
    }
    assert!(white_text_px > 4, "expected bright HUD text pixels");

    let color_pass = cap
        .capture_pass_3d(&l3, &hud, size, CapturePass3d::Color)
        .expect("color pass");
    assert!(px(&color_pass, 160, 90)[0] > 120);

    // Depth readback: front face at z = -4.0 -> 4.0 +- 0.02 m.
    let depth = cap.capture_depth_3d(&l3, size).expect("depth");
    assert!((depth.near - 0.1).abs() < 1e-3);
    assert!((depth.far - 100.0).abs() < 1e-3);
    let center_d = depth.depth_metres[90 * 320 + 160];
    assert!(
        (center_d - 4.0).abs() <= 0.02,
        "expected 4.0m +- 0.02, got {center_d}"
    );
    assert!(depth.depth_metres[0] >= depth.far - 0.1);

    // WorldNormal pass: front +Z box face reads [128, 128, 255].
    let norm = cap
        .capture_pass_3d(&l3, &DrawList::default(), size, CapturePass3d::WorldNormal)
        .expect("normals");
    let np = px(&norm, 160, 90);
    assert!(
        (i32::from(np[0]) - 128).abs() <= 1 && (i32::from(np[1]) - 128).abs() <= 1 && np[2] == 255,
        "expected +Z normal [128, 128, 255], got {np:?}"
    );
    assert_eq!(px(&norm, 0, 0)[3], 0);

    // ObjectId readback: single ID 42 + two 32-bit IDs differing only in top byte.
    let ids = cap.capture_ids_3d(&l3, size).expect("ids");
    assert_eq!(ids.ids[90 * 320 + 160], Some(42));
    assert_eq!(ids.ids[0], None);

    let mut two = DrawList3d::new();
    two.set_camera(cam_at_origin());
    two.push(
        0x0000_0001,
        box_item(
            WorldPos3::from_units(Fx::from_int(-1), Fx::ZERO, Fx::from_int(-5)),
            Color::Red,
        ),
    );
    two.push(
        0x0100_0001,
        box_item(
            WorldPos3::from_units(Fx::from_int(1), Fx::ZERO, Fx::from_int(-5)),
            Color::Blue,
        ),
    );
    let two_ids = cap.capture_ids_3d(&two, size).expect("two ids");
    let left = two_ids.ids.iter().flatten().any(|&v| v == 0x0000_0001);
    let right = two_ids.ids.iter().flatten().any(|&v| v == 0x0100_0001);
    assert!(left && right, "expected both distinct u32 draw IDs");
    assert_ne!(draw_id_to_rgb(0x0000_0001), draw_id_to_rgb(0x0100_0001));
    let id_img = cap
        .capture_pass_3d(&two, &DrawList::default(), size, CapturePass3d::ObjectId)
        .expect("id pass");
    assert_eq!(id_img.pixels, two_ids.image.pixels);

    // Wireframe pass: dark interior, lit LineList edges.
    let wire = cap
        .capture_pass_3d(&l3, &DrawList::default(), size, CapturePass3d::Wireframe)
        .expect("wireframe");
    let wp = px(&wire, 160, 90);
    assert!(
        wp[0] < 30 && wp[1] < 30 && wp[2] < 30,
        "expected dark interior {wp:?}"
    );
    let edge_lit = (55..75).any(|y| {
        let p = px(&wire, 160, y);
        p[0] > 150 || p[1] > 150 || p[2] > 150
    });
    assert!(
        edge_lit,
        "expected lit LineList edge across top edge of box"
    );
}
