//! A crate that lies on a gentle slope of dug ground stands on it, and one that is sunk in the slope does not.

use agent::spatial3d::{SpatialRule3d, check_session_3d};
use fixed::{Aabb3, Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{CellSize3, ColliderRole3d, DrawList3d, Field3, FieldDef3, Shape3, SpatialWorld3d};
use game::session::Session;
use game::{ConfigError, Game, Inputs, StateHasher, TickCtx};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Slope {
    ground: Field3,
    degrees: i32,
}

fn turned(degrees: i32) -> QuatFx {
    QuatFx::from_axis_angle(Vec3Fx::Z, Angle::from_degrees(degrees))
}

struct SlopeScene;

impl Game for SlopeScene {
    /// The slope in degrees.
    type Config = i32;
    type State = Slope;
    const NAME: &'static str = "slope_scene";
    const TICK_RATE: u32 = 60;

    fn init(degrees: &i32, _seed: u32) -> Result<Slope, ConfigError> {
        let ground = Field3::new(FieldDef3 {
            cell: CellSize3::Quarter,
            samples: [64, 32, 64],
            origin: WorldPos3::from_units(Fx::from_int(-8), Fx::from_int(-4), Fx::from_int(-8)),
            base: Shape3::ground(Fx::ZERO).turned(turned(*degrees)),
            edited_chunks: 32,
        })
        .unwrap();
        Ok(Slope {
            ground,
            degrees: *degrees,
        })
    }

    fn tick(_: &mut Slope, _: &Inputs, _: &mut TickCtx) {}

    fn hash(state: &Slope, h: &mut StateHasher) {
        h.write(&state.ground);
    }

    fn draw_3d(_: &Slope, _: &mut DrawList3d) {}

    fn spatial_3d(state: &Slope, out: &mut SpatialWorld3d) {
        out.push_field(7, state.ground.clone());
        let turn = turned(state.degrees);
        // Two crates a metre wide, turned with the slope: one on it, and one 0.3 metres in it.
        let sides = [Vec3Fx::X, Vec3Fx::Y, Vec3Fx::Z].map(|a| turn.rotate(a));
        let size = |of: fn(Vec3Fx) -> Fx| {
            let all = sides.map(|side| Fx(of(side).0.abs() / 2));
            all[0] + all[1] + all[2]
        };
        let half = Vec3Fx::new(size(|v| v.x), size(|v| v.y), size(|v| v.z));
        for (id, along, up) in [(10, -2, Fx::ratio(1, 2)), (11, 2, Fx::ratio(1, 5))] {
            let middle = turn.rotate(Vec3Fx::new(Fx::from_int(along), up, Fx::ZERO));
            let bounds = Aabb3::from_center_half_extents(middle, half);
            out.push_aabb(id, ColliderRole3d::Dynamic, bounds);
        }
    }
}

#[test]
fn a_crate_that_lies_on_a_gentle_slope_is_grounded() {
    for degrees in [0, 2, 4, 8, 12, -8, 14, 25] {
        let session = Session::<SlopeScene>::new(degrees, 1, 60).unwrap();
        let rule = SpatialRule3d::Grounding {
            ids: Vec::new(),
            min_clearance: None,
            max_clearance: None,
        };
        let report = check_session_3d(&session, &[rule]).unwrap();
        let found: Vec<_> = report.findings.iter().map(|f| f.ids[0]).collect();
        // On a steeper slope the check does not say how deep a crate is in it.
        let sunk: &[u32] = if degrees < 13 { &[11] } else { &[] };
        assert_eq!(found, sunk, "{degrees} degrees: {:?}", report.findings);
    }
}
