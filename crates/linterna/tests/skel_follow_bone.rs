//! Skeletal animation contract test 25 (rule 25): a scene node follows a bone through a turn and a non-uniform
//! scale, a reflection becomes a negative y scale, and shear is dropped as documented.

use linterna::fixed::{Affine, Angle, Fx, Vec2Fx, WorldPos};
use linterna::scene::{Node, Position, Scene};
use linterna::skel::conformance::chain;
use linterna::skel::{Pose, Skeleton, SkeletonId};

const U: i32 = 65536;

fn pose_of(data: linterna::skel::SkeletonData) -> (SkeletonId, Pose) {
    let id = SkeletonId::leak(data);
    (id, Skeleton::new(id, 0, 60, 0).pose())
}

#[test]
fn bone_follow_places_a_node() {
    let (id, pose) = pose_of(chain());
    let torso = id.data().bone("torso").expect("torso");
    // The torso is turned a quarter turn and scaled (2, 3) with its y axis reflected: [[0, 3], [2, 0]].
    let m = pose.bone(torso);
    assert_eq!(
        (m.a, m.b, m.c, m.d),
        (Fx::ZERO, Fx(3 * U), Fx(2 * U), Fx::ZERO)
    );
    let mut scene = Scene::default();
    let at = WorldPos::from_units(Fx(10 * U), Fx(-4 * U));
    let hand = scene.add_node(None, Node::new("sword")).expect("a node");
    scene
        .follow_bone(hand, &pose, torso, Position::World(at))
        .expect("follows");
    let world = scene.world_transform(hand).expect("a world transform");
    assert_eq!(world.position, at.offset(Vec2Fx::new(m.tx, m.ty)));
    assert_eq!(world.rotation, Angle(1 << 30), "a quarter turn");
    assert_eq!(
        world.scale,
        Vec2Fx::new(Fx(2 * U), Fx(-3 * U)),
        "mirrored, not turned round"
    );

    // A child follows from its parent's offset.
    let parent = scene.add_node(None, Node::new("hero")).expect("a node");
    let child = scene
        .add_node(Some(parent), Node::new("hat"))
        .expect("a node");
    let offset = Vec2Fx::new(Fx(U), Fx(2 * U));
    scene
        .follow_bone(child, &pose, torso, Position::Offset(offset))
        .expect("follows");
    let local = scene.node(child).expect("live").transform;
    assert_eq!(
        local.position,
        Position::Offset(Vec2Fx::new(offset.x + m.tx, offset.y + m.ty))
    );

    // A sheared bone keeps its x axis and loses its shear.
    let mut sheared = chain();
    let t = sheared.bone("torso").expect("torso").index();
    sheared.bones[t].setup.shear_y = Fx(150 * U);
    let (id, pose) = pose_of(sheared);
    let bone = id.data().bone("torso").expect("torso");
    let m: Affine = pose.bone(bone);
    assert_ne!(
        (m.b, m.d),
        (Fx(3 * U), Fx::ZERO),
        "the fixture is sheared now"
    );
    scene
        .follow_bone(hand, &pose, bone, Position::World(at))
        .expect("follows");
    let world = scene.world_transform(hand).expect("a world transform");
    assert_eq!((world.rotation, world.scale), (m.rotation(), m.scale()));
    let (sin, cos) = world.rotation.sin_cos();
    let x_axis = (
        (i64::from(world.scale.x.raw()) * i64::from(cos.raw())) >> 16,
        (i64::from(world.scale.x.raw()) * i64::from(sin.raw())) >> 16,
    );
    assert!(
        (x_axis.0 - i64::from(m.a.raw())).abs() < 64
            && (x_axis.1 - i64::from(m.c.raw())).abs() < 64,
        "{x_axis:?} vs {m:?}"
    );
    let area = (i64::from(world.scale.x.raw()) * i64::from(world.scale.y.raw())) >> 16;
    let det = (i64::from(m.a.raw()) * i64::from(m.d.raw())
        - i64::from(m.b.raw()) * i64::from(m.c.raw()))
        >> 16;
    assert!((area - det).abs() < 64, "area {area} vs {det}");
}
