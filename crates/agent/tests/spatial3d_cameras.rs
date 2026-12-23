use agent::registry::DynSession;
use agent::spatial3d::{CaptureCamera3d, CapturePassArg, resolve_camera, scene_bounds};
use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, ColliderRole3d, DrawItem3d, DrawList3d, Material3d, Pose3d, Primitive3d,
    Projection3d, SpatialWorld3d,
};
use game::session::Session;
use game::{Color, ConfigError, Game, Inputs, Rgba, StateHasher, TickCtx};

struct CameraTest3d;

impl Game for CameraTest3d {
    type Config = ();
    type State = ();
    const NAME: &'static str = "cam_test_3d";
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
        out.push(
            10,
            DrawItem3d::Primitive {
                pose: Pose3d {
                    pos: WorldPos3::from_units(Fx::from_int(4), Fx::from_int(1), Fx::ZERO),
                    rot: QuatFx::IDENTITY,
                },
                scale: Vec3Fx::splat(Fx::from_int(2)),
                shape: Primitive3d::Box,
                material: Material3d::pbr(Color::Rgba(Rgba::new(220, 60, 48, 255))),
                cast_shadows: true,
            },
        );
    }

    fn spatial_3d(_: &(), out: &mut SpatialWorld3d) {
        out.push_aabb(
            10,
            ColliderRole3d::Dynamic,
            fixed::Aabb3::from_center_half_extents(
                Vec3Fx::new(Fx::from_int(4), Fx::from_int(1), Fx::ZERO),
                Vec3Fx::ONE,
            ),
        );
        out.push_landmark(
            "cam_look",
            WorldPos3::from_units(Fx::ZERO, Fx::from_int(5), Fx::from_int(8)),
            QuatFx::IDENTITY,
        );
    }
}

#[test]
fn dyn_session_and_camera_3d_resolver_work_and_serialize_cleanly() {
    let sess: Box<dyn DynSession> = Box::new(Session::<CameraTest3d>::new((), 1, 10).unwrap());
    let mut dl = DrawList3d::new();
    let mut sw = SpatialWorld3d::new();
    sess.draw_3d(&mut dl);
    sess.spatial_3d(&mut sw);
    assert_eq!(dl.items().len(), 1);
    assert_eq!(sw.bodies.len(), 1);
    assert_eq!(sw.landmarks.len(), 1);

    let (center, rad) = scene_bounds(&dl, &sw, Some(&[10]));
    assert!((center[0] - 4.0).abs() < 0.01 && rad >= 1.5);

    let active = resolve_camera(&dl, &sw, &CaptureCamera3d::Active).unwrap();
    assert_eq!(active, dl.cameras()[0]);

    let bm = resolve_camera(&dl, &sw, &CaptureCamera3d::Bookmark("cam_look".into())).unwrap();
    assert_eq!(bm.eye, sw.landmarks[0].pos);
    assert!(resolve_camera(&dl, &sw, &CaptureCamera3d::Bookmark("missing".into())).is_err());

    let look = resolve_camera(
        &dl,
        &sw,
        &CaptureCamera3d::LookAt {
            eye: [0.0, 4.0, 0.0],
            target: [0.0, 0.0, 0.0],
            fov_deg: Some(70.0),
        },
    )
    .unwrap();
    assert_ne!(look.eye, active.eye);

    let orb = resolve_camera(
        &dl,
        &sw,
        &CaptureCamera3d::Orbit {
            target: [4.0, 1.0, 0.0],
            yaw_deg: 45.0,
            pitch_deg: 20.0,
            distance: 6.0,
        },
    )
    .unwrap();
    assert_ne!(orb.eye, active.eye);

    let parsed_cam: CaptureCamera3d = serde_json::from_str("\"sheet_4up\"").unwrap();
    assert_eq!(parsed_cam, CaptureCamera3d::Sheet4Up);
    let parsed_pass: CapturePassArg = serde_json::from_str("\"colliders\"").unwrap();
    assert_eq!(parsed_pass, CapturePassArg::Colliders);
}
