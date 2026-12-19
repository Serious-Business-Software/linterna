//! Skeletal animation contract test 25 through an animation (rule 25): a node following the arm while `aim` plays
//! turns with it tick by tick.

use linterna::fixed::{Fx, Vec2Fx, WorldPos};
use linterna::scene::{Node, Position, Scene};
use linterna::skel::conformance::layered;
use linterna::skel::{Skeleton, SkeletonId, TrackPlay};

#[test]
fn a_node_turns_with_an_animated_bone() {
    let id = SkeletonId::leak(layered());
    let arm = id.data().bone("arm").expect("arm");
    let mut sk = Skeleton::new(id, 0, 60, 0);
    let looping = TrackPlay {
        looping: true,
        ..TrackPlay::default()
    };
    sk.set(0, id.data().animation("aim").expect("aim"), looping);
    let mut scene = Scene::default();
    let sword = scene.add_node(None, Node::new("sword")).expect("a node");
    let at = WorldPos::from_units(Fx(3 * 65536), Fx::ZERO);
    let mut turns = Vec::new();
    for tick in [0, 5, 10, 15] {
        sk.advance(tick, &mut Vec::new());
        let pose = sk.pose();
        scene
            .follow_bone(sword, &pose, arm, Position::World(at))
            .expect("follows");
        let world = scene.world_transform(sword).expect("a world transform");
        let m = pose.bone(arm);
        assert_eq!(
            world.position,
            at.offset(Vec2Fx::new(m.tx, m.ty)),
            "tick {tick}"
        );
        assert_eq!(
            (world.rotation, world.scale),
            (m.rotation(), m.scale()),
            "tick {tick}"
        );
        turns.push(world.rotation);
    }
    turns.dedup();
    assert!(turns.len() > 1, "the arm turns: {turns:?}");
}
