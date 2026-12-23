#![cfg(feature = "d3")]

use fixed::{Angle, Fx, QuatFx, Vec2Fx, Vec3Fx, WorldPos, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, Light3dKind, Material3d, Pose3d, Primitive3d, Projection3d,
};
use game::render::{RenderPlan, Viewport};
use game::text::{Align, FontId};
use game::{Color, DrawItem, DrawList, Space, View};
use render::capture::Capturer;
use render::compose::GameFrame;
use render::d3::AOV_3D_WGSL;
use render::d3::aov::{CapturePass3d, cam_near_far, decode_depth, decode_ids, draw_id_to_rgb};
use render::readback::RgbaImage;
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

#[test]
fn empty_3d_list_keeps_2d_capture_byte_identical() {
    let mut cap = Capturer::new().expect("headless gpu");
    let mut l2 = DrawList::default();
    l2.push(
        1,
        false,
        DrawItem::Rect {
            center: WorldPos::default(),
            half: Vec2Fx::new(Fx::from_int(3), Fx::from_int(2)),
            color: Color::Green,
        },
    );
    l2.push_in(
        Space::Screen,
        2,
        false,
        DrawItem::Rect {
            center: WorldPos::from_units(Fx::from_int(160), Fx::from_int(80)),
            half: Vec2Fx::new(Fx::from_int(60), Fx::from_int(24)),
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
fn hud_composites_over_3d_without_ambient_darkening() {
    let mut cap = Capturer::new().expect("headless gpu");
    let size = [320, 180];
    let mut l3 = DrawList3d::new();
    l3.set_camera(cam_at_origin());
    l3.push(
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
    l3.push(
        42,
        box_item(
            WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx(-4 * 65536 - 32768)),
            Color::Red,
        ),
    );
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
            half: Vec2Fx::new(Fx::from_int(120), Fx::from_int(56)),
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

    let px = |img: &RgbaImage, x: usize, y: usize| -> [u8; 4] {
        let i = (y * img.width as usize + x) * 4;
        [
            img.pixels[i],
            img.pixels[i + 1],
            img.pixels[i + 2],
            img.pixels[i + 3],
        ]
    };
    assert_eq!(px(&combined, 160, 90), px(&ref_3d, 160, 90));
    assert!(px(&combined, 160, 90)[0] > 120);
    let corner_hud = px(&combined, 20, 20);
    assert!(corner_hud[1] > 150 && corner_hud[2] > 150 && corner_hud[0] < 90);
    let white_px = (16..34)
        .flat_map(|y| (20..70).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let p = px(&combined, x, y);
            p[0] > 220 && p[1] > 220 && p[2] > 220
        })
        .count();
    assert!(white_px > 4, "expected bright HUD text pixels");
}

#[test]
fn aov_wgsl_portable_and_readback_decoders() {
    assert!(
        portable_violations(AOV_3D_WGSL).is_empty(),
        "AOV WGSL violations: {:?}",
        portable_violations(AOV_3D_WGSL)
    );
    let _ = CapturePass3d::Wireframe;

    let mut l3 = DrawList3d::new();
    l3.set_camera(cam_at_origin());
    l3.push(
        42,
        box_item(
            WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(-5)),
            Color::Red,
        ),
    );
    l3.push(
        0x0100_0001,
        box_item(
            WorldPos3::from_units(Fx::from_int(2), Fx::ZERO, Fx::from_int(-5)),
            Color::Blue,
        ),
    );

    let (near, far) = cam_near_far(&l3);
    assert!((near - 0.1).abs() < 1e-4 && (far - 100.0).abs() < 1e-4);

    let t = (4.0 - near) / (far - near);
    let q = (t * 16_777_215.0 + 0.5).floor() as u32;
    let d_img = RgbaImage {
        width: 2,
        height: 1,
        pixels: vec![
            ((q >> 16) & 255) as u8,
            ((q >> 8) & 255) as u8,
            (q & 255) as u8,
            255,
            255,
            255,
            255,
            0,
        ],
    };
    let d = decode_depth(d_img, near, far);
    assert!((d.depth_metres[0] - 4.0).abs() < 1e-4);
    assert!((d.depth_metres[1] - far).abs() < 1e-4);

    let id_img = RgbaImage {
        width: 3,
        height: 1,
        pixels: vec![0, 0, 0, 255, 1, 0, 0, 255, 0, 0, 0, 0],
    };
    let ids = decode_ids(id_img, &l3);
    assert_eq!(ids.ids, vec![Some(42), Some(0x0100_0001), None]);
    assert_ne!(draw_id_to_rgb(0x0000_0001), draw_id_to_rgb(0x0100_0001));
}
