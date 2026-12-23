use agent::registry::DynSession;
use agent::spatial3d::{CaptureCamera3d, CapturePassArg, render_capture_3d};
use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, ColliderRole3d, DrawItem3d, DrawList3d, Environment3d, Light3dKind, Material3d,
    Pose3d, Primitive3d, Projection3d, Sky3d, SpatialWorld3d, Tonemap3d,
};
use game::session::Session;
use game::{Color, ConfigError, Game, Inputs, Rgba, StateHasher, TickCtx};
use render::capture::Capturer;
use render::readback::RgbaImage;

struct TestScene3d;

impl Game for TestScene3d {
    type Config = ();
    type State = ();
    const NAME: &'static str = "test_scene_3d";
    const TICK_RATE: u32 = 60;

    fn init(_: &(), _: u32) -> Result<(), ConfigError> {
        Ok(())
    }

    fn tick(_: &mut (), _: &Inputs, _: &mut TickCtx) {}
    fn hash(_: &(), _: &mut StateHasher) {}

    fn draw_3d(_: &(), out: &mut DrawList3d) {
        out.set_camera(Camera3d::look_at(
            WorldPos3::from_units(Fx::ZERO, Fx::from_int(3), Fx::from_int(9)),
            WorldPos3::from_units(Fx::ZERO, Fx::from_int(1), Fx::ZERO),
            Vec3Fx::Y,
            Projection3d::Perspective {
                fov_y: Angle::from_degrees(60),
                near: Fx::ratio(1, 5),
                far: Fx::from_int(80),
            },
        ));
        out.set_environment(Environment3d {
            sky: Sky3d::Solid(Color::Rgba(Rgba::new(70, 95, 135, 255))),
            ambient_intensity: Fx::ratio(1, 2),
            fog: None,
            tonemap: Tonemap3d::Agx,
        });
        out.push(
            1,
            DrawItem3d::Light {
                kind: Light3dKind::Directional {
                    direction: Vec3Fx::new(Fx::ratio(-1, 2), Fx::from_int(-1), Fx::ratio(-1, 2)),
                },
                color: Color::White,
                intensity: Fx::from_int(3),
                shadows: true,
            },
        );
        out.push(
            2,
            DrawItem3d::Primitive {
                pose: Pose3d {
                    pos: WorldPos3::from_units(Fx::from_int(2), Fx::from_int(1), Fx::ZERO),
                    rot: QuatFx::IDENTITY,
                },
                scale: Vec3Fx::splat(Fx::from_int(2)),
                shape: Primitive3d::Box,
                material: Material3d::pbr(Color::Rgba(Rgba::new(220, 60, 48, 255))),
                cast_shadows: true,
            },
        );
        out.push(
            3,
            DrawItem3d::Primitive {
                pose: Pose3d {
                    pos: WorldPos3::from_units(Fx::ZERO, Fx::ratio(-1, 2), Fx::ZERO),
                    rot: QuatFx::IDENTITY,
                },
                scale: Vec3Fx::new(Fx::from_int(12), Fx::ONE, Fx::from_int(12)),
                shape: Primitive3d::Box,
                material: Material3d::pbr(Color::Rgba(Rgba::new(90, 150, 96, 255))),
                cast_shadows: false,
            },
        );
    }

    fn spatial_3d(_: &(), out: &mut SpatialWorld3d) {
        out.push_aabb(
            2,
            ColliderRole3d::Dynamic,
            fixed::Aabb3::from_center_half_extents(
                Vec3Fx::new(Fx::from_int(2), Fx::from_int(1), Fx::ZERO),
                Vec3Fx::ONE,
            ),
        );
        out.push_aabb(
            3,
            ColliderRole3d::Static,
            fixed::Aabb3::from_center_half_extents(
                Vec3Fx::new(Fx::ZERO, Fx::ratio(-1, 2), Fx::ZERO),
                Vec3Fx::new(Fx::from_int(6), Fx::ratio(1, 2), Fx::from_int(6)),
            ),
        );
        out.push_landmark(
            "cam_look",
            WorldPos3::from_units(Fx::ZERO, Fx::from_int(4), Fx::from_int(8)),
            QuatFx::IDENTITY,
        );
        out.push_nav_tri(
            [
                Vec3Fx::new(Fx::from_int(-2), Fx::ZERO, Fx::from_int(-2)),
                Vec3Fx::new(Fx::from_int(2), Fx::ZERO, Fx::from_int(-2)),
                Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(2)),
            ],
            true,
        );
    }
}

fn crop(img: &RgbaImage, x0: u32, y0: u32, w: u32, h: u32) -> Vec<[u8; 4]> {
    let mut out = Vec::with_capacity((w * h) as usize);
    for y in y0..y0 + h {
        for x in x0..x0 + w {
            out.push(img.pixel(x, y));
        }
    }
    out
}

#[test]
fn dyn_session_and_sheet_4up_render_distinct_quadrants_and_passes() {
    let sess: Box<dyn DynSession> = Box::new(Session::<TestScene3d>::new((), 1, 10).unwrap());
    let mut dl = DrawList3d::new();
    sess.draw_3d(&mut dl);
    assert_eq!(dl.items().len(), 3);
    let mut sw = SpatialWorld3d::new();
    sess.spatial_3d(&mut sw);
    assert_eq!(sw.bodies.len(), 2);

    let mut capturer = Capturer::new().expect("capturer");
    let (sheet, desc) = render_capture_3d(
        &mut capturer,
        sess.as_ref(),
        [320, 180],
        Some(&CaptureCamera3d::Sheet4Up),
        None,
    )
    .expect("sheet_4up capture");
    assert_eq!((sheet.width, sheet.height), (320, 180));
    assert!(desc.contains("sheet_4up"));

    let q_tl = crop(&sheet, 0, 0, 160, 90);
    let q_tr = crop(&sheet, 160, 0, 160, 90);
    let q_bl = crop(&sheet, 0, 90, 160, 90);
    let q_br = crop(&sheet, 160, 90, 160, 90);
    assert_ne!(q_tl, q_tr);
    assert_ne!(q_tl, q_bl);
    assert_ne!(q_bl, q_br);

    for pass in [
        CapturePassArg::Depth,
        CapturePassArg::Id,
        CapturePassArg::Normal,
        CapturePassArg::Wireframe,
        CapturePassArg::Colliders,
        CapturePassArg::Navmesh,
    ] {
        let (img, _) = render_capture_3d(&mut capturer, sess.as_ref(), [160, 90], None, Some(pass))
            .expect("pass capture");
        assert_eq!((img.width, img.height), (160, 90));
        assert!(
            img.pixels
                .chunks_exact(4)
                .any(|p| p != img.pixels[0..4].as_ref())
        );
    }

    let (orbit_img, _) = render_capture_3d(
        &mut capturer,
        sess.as_ref(),
        [160, 90],
        Some(&CaptureCamera3d::FrameIds(vec![2])),
        None,
    )
    .expect("frame_ids capture");
    assert_eq!((orbit_img.width, orbit_img.height), (160, 90));
}
