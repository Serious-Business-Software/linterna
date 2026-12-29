//! Ground that can be dug is in the collider picture, and a crate that stands on it stands on something.

use agent::spatial3d::{CapturePassArg, SpatialRule3d, check_session_3d, render_capture_3d};
use fixed::{Aabb3, Angle, Fx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, CellSize3, ColliderRole3d, DrawList3d, Field3, FieldDef3, FieldEdit3, Projection3d,
    Shape3, SpatialWorld3d,
};
use game::session::Session;
use game::{ConfigError, Game, Inputs, StateHasher, TickCtx};
use render::capture::Capturer;
use serde::{Deserialize, Serialize};

/// Flat ground with a round pit under the third crate.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Pit {
    ground: Field3,
}

struct PitScene;

/// The lowest side of each crate, a metre wide, and where it is along X.
const CRATES: [(i32, Fx); 3] = [(-4, Fx::ZERO), (0, Fx::ONE), (4, Fx::ZERO)];

impl Game for PitScene {
    type Config = ();
    type State = Pit;
    const NAME: &'static str = "pit_scene";
    const TICK_RATE: u32 = 60;

    fn init(_: &(), _seed: u32) -> Result<Pit, ConfigError> {
        let m = Fx::from_int;
        let mut ground = Field3::new(FieldDef3 {
            cell: CellSize3::Quarter,
            samples: [64, 32, 64],
            origin: WorldPos3::from_units(m(-8), m(-6), m(-8)),
            base: Shape3::ground(Fx::ZERO),
            edited_chunks: 32,
        })
        .unwrap();
        let hole = Shape3::ball(m(2)).at(Vec3Fx::new(m(4), Fx::ZERO, Fx::ZERO));
        ground.edit(&FieldEdit3::carve(hole)).unwrap();
        Ok(Pit { ground })
    }

    fn tick(_: &mut Pit, _: &Inputs, _: &mut TickCtx) {}

    fn hash(state: &Pit, h: &mut StateHasher) {
        h.write(&state.ground);
    }

    fn draw_3d(_: &Pit, out: &mut DrawList3d) {
        let m = Fx::from_int;
        out.set_camera(Camera3d::look_at(
            WorldPos3::from_units(m(0), m(12), m(6)),
            WorldPos3::ORIGIN,
            Vec3Fx::Y,
            Projection3d::Perspective {
                fov_y: Angle::from_degrees(50),
                near: Fx::ratio(1, 5),
                far: m(100),
            },
        ));
    }

    fn spatial_3d(state: &Pit, out: &mut SpatialWorld3d) {
        out.push_field(7, state.ground.clone());
        let half = Vec3Fx::splat(Fx::ratio(1, 2));
        for (id, (x, low)) in (10..).zip(CRATES) {
            let middle = Vec3Fx::new(Fx::from_int(x), low + half.y, Fx::ZERO);
            let bounds = Aabb3::from_center_half_extents(middle, half);
            out.push_aabb(id, ColliderRole3d::Dynamic, bounds);
        }
    }
}

#[test]
fn only_crates_in_the_air_are_reported() {
    let session = Session::<PitScene>::new((), 1, 60).unwrap();
    let rule = SpatialRule3d::Grounding {
        ids: Vec::new(),
        min_clearance: None,
        max_clearance: None,
    };
    let report = check_session_3d(&session, &[rule]).unwrap();
    let ids: Vec<_> = report.findings.iter().map(|f| f.ids.clone()).collect();
    assert_eq!(ids, [vec![11], vec![12]], "{:?}", report.findings);
    assert_eq!(report.findings[0].measure, "1.0000");
}

#[test]
fn the_ground_is_in_the_collider_picture() {
    let session = Session::<PitScene>::new((), 1, 60).unwrap();
    let mut capturer = Capturer::new().unwrap();
    let pass = Some(CapturePassArg::Colliders);
    let (image, _) = render_capture_3d(&mut capturer, &session, [160, 120], None, pass).unwrap();
    // Blue ground at the lower left, darker than the crates and unlike the sky.
    let [red, _, blue, _] = image.pixel(20, 100);
    assert!(blue > red + 30, "{:?}", image.pixel(20, 100));
    assert_ne!(
        image.pixel(20, 100),
        image.pixel(1, 1),
        "the sky is seen past the ground"
    );
}
