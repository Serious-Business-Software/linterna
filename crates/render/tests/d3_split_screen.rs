#![cfg(feature = "d3")]

use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, Environment3d, Material3d, Pose3d, Primitive3d, Projection3d,
    Shading3d, Sky3d, Tonemap3d,
};
use game::render::Viewport;
use game::text::{Align, FontId};
use game::{Color, DrawItem, DrawList, Space};
use render::capture::{CapturePass3d, Capturer};

fn unlit_box(pos: WorldPos3, color: Color) -> DrawItem3d {
    DrawItem3d::Primitive {
        pose: Pose3d {
            pos,
            rot: QuatFx::IDENTITY,
        },
        scale: Vec3Fx::ONE,
        shape: Primitive3d::Box,
        material: Material3d {
            shading: Shading3d::Unlit,
            ..Material3d::pbr(color)
        },
        cast_shadows: false,
    }
}

fn cam(target: WorldPos3, viewport: Viewport) -> Camera3d {
    let proj = Projection3d::Perspective {
        fov_y: Angle::from_degrees(60),
        near: Fx::from_int(1) / Fx::from_int(10),
        far: Fx::from_int(100),
    };
    let mut c = Camera3d::look_at(WorldPos3::default(), target, Vec3Fx::Y, proj);
    c.viewport = viewport;
    c
}

#[test]
fn two_cameras_draw_in_their_own_halves() {
    let mut cap = Capturer::new().expect("headless gpu");
    let size = [320, 180];

    let mut list = DrawList3d::new();
    list.set_environment(Environment3d {
        sky: Sky3d::Solid(Color::Black),
        ambient_intensity: Fx::ZERO,
        fog: None,
        tonemap: Tonemap3d::None,
    });
    list.set_camera(cam(
        WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(-4)),
        Viewport::LEFT_HALF,
    ));
    list.add_camera(cam(
        WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(4)),
        Viewport::RIGHT_HALF,
    ));
    list.push(
        10,
        unlit_box(
            WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(-4)),
            Color::Red,
        ),
    );
    list.push(
        20,
        unlit_box(
            WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(4)),
            Color::Blue,
        ),
    );

    let img = cap
        .capture_3d(&list, &DrawList::default(), size)
        .expect("capture");
    assert_eq!(cap.composer().d3().last_tonemap_passes, 1);
    let px = |x: usize, y: usize| -> [u8; 4] {
        let i = (y * img.width as usize + x) * 4;
        [
            img.pixels[i],
            img.pixels[i + 1],
            img.pixels[i + 2],
            img.pixels[i + 3],
        ]
    };

    let left = px(80, 90);
    let right = px(240, 90);
    assert!(
        left[0] > 180 && left[2] < 80,
        "expected red left center, got {left:?}"
    );
    assert!(
        right[2] > 180 && right[0] < 80,
        "expected blue right center, got {right:?}"
    );

    for y in 0..180 {
        for x in 0..160 {
            let p = px(x, y);
            assert!(p[2] <= p[0] + 20, "blue bleed on left at ({x},{y}): {p:?}");
        }
        for x in 160..320 {
            let p = px(x, y);
            assert!(p[0] <= p[2] + 20, "red bleed on right at ({x},{y}): {p:?}");
        }
    }

    // Diagnostic ObjectId, Depth, WorldNormal, and Wireframe captures cover both viewports.
    let ids = cap.capture_ids_3d(&list, size).expect("ids");
    assert_eq!(ids.ids[90 * 320 + 80], Some(10));
    assert_eq!(ids.ids[90 * 320 + 240], Some(20));
    let depth = cap.capture_depth_3d(&list, size).expect("depth");
    assert!((depth.depth_metres[90 * 320 + 80] - 3.5).abs() <= 0.03);
    assert!((depth.depth_metres[90 * 320 + 240] - 3.5).abs() <= 0.03);
    let norm = cap
        .capture_pass_3d(
            &list,
            &DrawList::default(),
            size,
            CapturePass3d::WorldNormal,
        )
        .expect("norm");
    let ni_l = (90 * 320 + 80) * 4;
    let ni_r = (90 * 320 + 240) * 4;
    assert_eq!(norm.pixels[ni_l + 2], 255);
    assert!(norm.pixels[ni_r + 2] <= 1);
    let wire = cap
        .capture_pass_3d(&list, &DrawList::default(), size, CapturePass3d::Wireframe)
        .expect("wire");
    assert!(wire.pixels[ni_l] < 30 && wire.pixels[ni_r] < 30);

    // 2D Space::Screen HUD composites once over both split-screen halves.
    let mut hud = DrawList::default();
    hud.push_in(
        Space::Screen,
        1,
        false,
        DrawItem::Rect {
            center: fixed::WorldPos::from_units(Fx::from_int(640), Fx::from_int(80)),
            half: fixed::Vec2Fx::new(Fx::from_int(320), Fx::from_int(24)),
            color: Color::White,
        },
    );
    hud.push_in(
        Space::Screen,
        2,
        false,
        DrawItem::Text {
            pos: fixed::WorldPos::from_units(Fx::from_int(600), Fx::from_int(68)),
            text: "SPLIT".into(),
            font: FontId::DEFAULT,
            px: 20,
            color: Color::Black,
            align: Align::Left,
            max_width: None,
            layer: 1,
        },
    );
    let with_hud = cap.capture_3d(&list, &hud, size).expect("hud");
    assert_eq!(cap.composer().d3().last_tonemap_passes, 1);
    let hi_l = (20 * 320 + 120) * 4;
    let hi_r = (20 * 320 + 200) * 4;
    assert!(with_hud.pixels[hi_l] > 200 && with_hud.pixels[hi_r] > 200);

    // Four quadrants also render simultaneously without bleed.
    let mut quad = DrawList3d::new();
    quad.set_environment(list.environment());
    quad.push(
        10,
        unlit_box(
            WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(-4)),
            Color::Red,
        ),
    );
    quad.push(
        20,
        unlit_box(
            WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(4)),
            Color::Blue,
        ),
    );
    quad.set_camera(cam(
        WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(-4)),
        Viewport::quadrant(0),
    ));
    quad.add_camera(cam(
        WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(4)),
        Viewport::quadrant(1),
    ));
    quad.add_camera(cam(
        WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(4)),
        Viewport::quadrant(2),
    ));
    quad.add_camera(cam(
        WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(-4)),
        Viewport::quadrant(3),
    ));
    let qimg = cap
        .capture_3d(&quad, &DrawList::default(), size)
        .expect("quad");
    let qpx = |x: usize, y: usize| -> [u8; 4] {
        let i = (y * qimg.width as usize + x) * 4;
        [
            qimg.pixels[i],
            qimg.pixels[i + 1],
            qimg.pixels[i + 2],
            qimg.pixels[i + 3],
        ]
    };
    assert!(qpx(80, 45)[0] > 180 && qpx(240, 45)[2] > 180);
    assert!(qpx(80, 135)[2] > 180 && qpx(240, 135)[0] > 180);

    // Single camera list continues to render full screen cleanly.
    let mut single = DrawList3d::new();
    single.set_environment(list.environment());
    single.set_camera(cam(
        WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(-4)),
        Viewport::FULL,
    ));
    single.push(
        10,
        unlit_box(
            WorldPos3::from_units(Fx::ZERO, Fx::ZERO, Fx::from_int(-4)),
            Color::Red,
        ),
    );
    let simg = cap
        .capture_3d(&single, &DrawList::default(), size)
        .expect("single");
    let ci = (90 * 320 + 160) * 4;
    assert!(simg.pixels[ci] > 180 && simg.pixels[ci + 2] < 80);
}
