//! What stands on dug ground, what is sunk in it, and what only touches a wall or a ceiling of it.

use agent::spatial3d::{SpatialRule3d, check_session_3d};
use fixed::{Aabb3, Fx, Vec3Fx, WorldPos3};
use game::d3::{
    CellSize3, ColliderRole3d, DrawList3d, Field3, FieldDef3, FieldEdit3, Shape3, SpatialWorld3d,
};
use game::session::Session;
use game::{ConfigError, Game, Inputs, StateHasher, TickCtx};
use serde::{Deserialize, Serialize};

/// Level ground with a deep square shaft at X = 4 and a tunnel under X = -4.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Dug {
    ground: Field3,
}

struct DugScene;

fn at(x: i32, y: i32, z: i32) -> Vec3Fx {
    Vec3Fx::new(Fx::ratio(x, 1000), Fx::ratio(y, 1000), Fx::ratio(z, 1000))
}

/// The middle of each crate, a metre wide, in thousandths of a metre.
const CRATES: [(u32, i32, i32); 6] = [
    // On the ground, sunk by 0.4 metres, and over it.
    (10, 0, 500),
    (11, 1500, 100),
    (12, -1500, 900),
    // In the air of the shaft, against its wall.
    (13, 3450, -1500),
    // Under the ceiling of the tunnel, and on its floor.
    (14, -5520, -2450),
    (15, -4480, -3500),
];

impl Game for DugScene {
    type Config = ();
    type State = Dug;
    const NAME: &'static str = "dug_scene";
    const TICK_RATE: u32 = 60;

    fn init(_: &(), _seed: u32) -> Result<Dug, ConfigError> {
        let mut ground = Field3::new(FieldDef3 {
            cell: CellSize3::Quarter,
            samples: [64, 32, 64],
            origin: WorldPos3::ORIGIN.offset(at(-8000, -6000, -8000)),
            base: Shape3::ground(Fx::ZERO),
            edited_chunks: 64,
        })
        .unwrap();
        let shaft = Shape3::block(at(1000, 4000, 1000), Fx::ZERO).at(at(4000, 0, 0));
        let tunnel = Shape3::block(at(1000, 1000, 2000), Fx::ZERO).at(at(-5000, -3000, 0));
        for hole in [shaft, tunnel] {
            ground.edit(&FieldEdit3::carve(hole)).unwrap();
        }
        Ok(Dug { ground })
    }

    fn tick(_: &mut Dug, _: &Inputs, _: &mut TickCtx) {}

    fn hash(state: &Dug, h: &mut StateHasher) {
        h.write(&state.ground);
    }

    fn draw_3d(_: &Dug, _: &mut DrawList3d) {}

    fn spatial_3d(state: &Dug, out: &mut SpatialWorld3d) {
        out.push_field(7, state.ground.clone());
        for (id, x, y) in CRATES {
            let bounds = Aabb3::from_center_half_extents(at(x, y, 0), at(500, 500, 500));
            out.push_aabb(id, ColliderRole3d::Dynamic, bounds);
        }
    }
}

#[test]
fn only_what_stands_on_the_ground_is_grounded() {
    let session = Session::<DugScene>::new((), 1, 60).unwrap();
    let rule = SpatialRule3d::Grounding {
        ids: Vec::new(),
        min_clearance: Some(-0.05),
        max_clearance: Some(0.05),
    };
    let report = check_session_3d(&session, &[rule]).unwrap();
    let found: Vec<_> = (report.findings.iter())
        .map(|f| (f.ids[0], f.measure.parse::<f32>().unwrap()))
        .collect();
    let expected = [(11, -0.4), (12, 0.4), (13, 2.0), (14, 1.05)];
    assert_eq!(found.len(), expected.len(), "{found:?}");
    for ((id, gap), (want, about)) in found.iter().zip(expected) {
        assert!(*id == want && (gap - about).abs() < 0.03, "{found:?}");
    }
}
