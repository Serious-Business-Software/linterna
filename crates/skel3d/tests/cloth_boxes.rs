//! Which ways and colliders are looked at in a tick (cloth contract, CLO-32).

mod cloth_kit;

use cloth_kit::{curtain, id, places, saved_points, still, turned, vec};
use fixed::{Fx, Vec3Fx, WorldPos3};
use skel3d::{
    ClothCollider3d, ClothFeel3d, ClothRig3d, ClothState3d, ClothWorld3d, WorldCollider3d,
};

/// A ribbon of one bone that the animation throws to the side in the second tick, with a ball where it arrives.
fn thrown(ball: Option<ClothCollider3d>, ticks: usize) -> ClothState3d {
    let feel = ClothFeel3d {
        hertz: [Fx::from_int(20); 2],
        gravity: Fx::ZERO,
        radius: Fx::ratio(1, 10),
        groups: 1,
        ..ClothFeel3d::cloak()
    };
    let (rig, sheet) = curtain(1, 1, feel);
    let cloth = ClothRig3d::new(&rig, 60, vec![sheet]).unwrap();
    let mut state = ClothState3d::new();
    for t in 0..ticks {
        let mut pose = rig.setup_pose_eval();
        if t > 0 {
            pose.local[usize::from(id(0, 0, 1).0)].rot = turned(Vec3Fx::Z, 90);
        }
        let world = ClothWorld3d {
            colliders: ball.as_slice(),
            ..ClothWorld3d::default()
        };
        cloth.step(&mut state, still(), &mut pose, world);
    }
    state
}

/// A sphere that touches nothing before the throw. The end of the ribbon goes from (0, 0.7) to (0.3, 1).
fn ball(at: Vec3Fx) -> ClothCollider3d {
    let at = WorldPos3::ORIGIN.offset(at);
    let shape = WorldCollider3d {
        from: at,
        to: at,
        radius: Fx::ratio(3, 100),
        groups: 1,
    };
    ClothCollider3d { key: 1, shape }
}

#[test]
fn what_a_way_is_not_headed_for_is_looked_at_in_the_next_tick() {
    // The box round the ribbon at rest ends at 0.1625 to the side and the ball begins at 0.17.
    let far = ball(vec(20, 100, 0));
    assert_eq!(
        saved_points(&thrown(Some(far), 2)),
        saved_points(&thrown(None, 2))
    );
    assert!(places(&thrown(Some(far), 2))[1][0] > 0.1);
    // Now it has the speed, and the ball is in its way.
    assert_ne!(
        saved_points(&thrown(Some(far), 3)),
        saved_points(&thrown(None, 3))
    );
    // A ball that begins at 0.155 is looked at in the tick of the throw.
    let near = ball(Vec3Fx::new(Fx::ratio(185, 1000), Fx::ONE, Fx::ZERO));
    assert_ne!(
        saved_points(&thrown(Some(near), 2)),
        saved_points(&thrown(None, 2))
    );
}

#[test]
fn a_hundred_colliders_push_as_one_does() {
    // Those that are nowhere near do not change what the near one does, wherever it is among them.
    let near = ball(vec(3, 85, 2));
    let alone = thrown(Some(near), 1);
    assert_ne!(saved_points(&alone), saved_points(&thrown(None, 1)));
    let feel = ClothFeel3d {
        hertz: [Fx::from_int(20); 2],
        gravity: Fx::ZERO,
        radius: Fx::ratio(1, 10),
        groups: 1,
        ..ClothFeel3d::cloak()
    };
    let (rig, sheet) = curtain(1, 1, feel);
    let cloth = ClothRig3d::new(&rig, 60, vec![sheet]).unwrap();
    for key in [0, 63, 64, 99] {
        let mut all: Vec<ClothCollider3d> = (0..100)
            .map(|i| ClothCollider3d {
                key: i,
                ..ball(vec(300 + i as i32, 0, 0))
            })
            .collect();
        all[key].shape = near.shape;
        let mut state = ClothState3d::new();
        let world = ClothWorld3d {
            colliders: &all,
            ..ClothWorld3d::default()
        };
        cloth.step(&mut state, still(), &mut rig.setup_pose_eval(), world);
        assert_eq!(saved_points(&state), saved_points(&alone), "{key}");
    }
}
