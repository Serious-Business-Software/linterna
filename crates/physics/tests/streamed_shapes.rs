//! Test 52 (shapes and maps contract, fixed rules 13, 14 and 15): test 41's comparison with shapes
//! as the static content. On the fixed backend, a ball rolls across 40 chunks under a following
//! focus over stitched filled slabs and a one-sided chain floor, past a two-sided loop and an
//! open chain overhead, and moves exactly as in the fully loaded reference run, while a far crate
//! on tiles is parked without changing it.

mod shapes_streaming;

use physics::*;
use shapes_streaming::*;
use std::collections::{BTreeMap, BTreeSet};
use world::stream::{Focus, FocusId};

fn chunk_x(at: WorldPos) -> i32 {
    TileCoord::from_world_pos(at).unwrap().split().0.x
}

#[test]
fn streamed_shapes_match_fully_loaded_world() {
    let quadrants: BTreeMap<FocusId, Focus> = [(-33, -33), (32, -33), (-33, 32), (32, 32)]
        .into_iter()
        .zip(0..)
        .map(|((cx, cy), i)| {
            let at = w(cx * 16 + 8, cy * 16 + 8);
            let focus = Focus {
                at,
                load: 32,
                keep: 32,
            };
            (FocusId(i), focus)
        })
        .collect();
    let mut reference = Streamed::new(true);
    let mut streamed = Streamed::new(false);
    let mut setup: Vec<PhysicsCommand> = ball_at(1, -400, 240).into();
    setup.extend(crate_at(2, -900));
    let first = reference.tick(&quadrants, &setup);
    assert_eq!(reference.residency.resident().count(), 16_900);
    assert!(first.parks().is_empty());
    let begin = w(-400, 0);
    let batch = streamed.tick(&following(begin), &setup);
    assert!(batch.parks().is_empty(), "named bodies stay as they are");
    assert_eq!(streamed.pose(1), reference.pose(1));
    let mut shape_colliders_seen = BTreeSet::new();
    for tick in 1..240 {
        let batch = streamed.tick(&following(streamed.pose(1).position), &[]);
        let ref_batch = reference.tick(&quadrants, &[]);
        assert!(ref_batch.parks().is_empty() && ref_batch.unparks().is_empty());
        if tick == 1 {
            assert_eq!(batch.parks(), &[BodyId(2)]);
        } else {
            assert!(
                batch.parks().is_empty() && batch.unparks().is_empty(),
                "tick {tick}"
            );
        }
        assert_eq!(streamed.pose(1), reference.pose(1), "tick {tick}");
        assert!(streamed.world.topology().unwrap().is_parked(BodyId(2)));
        for command in &batch.commands {
            if let PhysicsCommand::InsertCollider(
                id,
                ColliderDef {
                    shape: ColliderShape::Chain(_),
                    ..
                },
            ) = command
            {
                shape_colliders_seen.insert(*id);
            }
        }
    }
    let crossed = chunk_x(streamed.pose(1).position) - chunk_x(begin);
    assert!(crossed >= 40, "crossed only {crossed} chunks");
    let ball = w(0, 0).delta_to(streamed.pose(1).position);
    assert!(
        ball.x > Fx::from_int(420),
        "never reached the chain floor: {ball:?}"
    );
    assert!(
        shape_colliders_seen.len() >= 3,
        "only {} shape chains streamed",
        shape_colliders_seen.len()
    );
    assert_ne!(
        reference.pose(2),
        streamed.pose(2),
        "the far crate never moved"
    );
}
