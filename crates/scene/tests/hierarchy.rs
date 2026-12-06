//! Generational ids, reparenting, sibling order, removal, traversal and path lookup.

use fixed::{Fx, Vec2Fx, WorldPos};
use scene::{Node, Scene, SceneError, Transform};

fn v(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

fn world_xys(world: scene::WorldTransform) -> (i32, i32) {
    let delta = WorldPos::default().delta_to(world.position);
    (delta.x.raw(), delta.y.raw())
}

#[test]
fn removed_slots_are_reused_only_with_a_new_generation() {
    let mut scene = Scene::<()>::new();
    let root = scene.add_root(Node::new("root"));
    let first = scene.add_child(root, Node::new("first")).unwrap();
    scene.remove(first).unwrap();
    let second = scene.add_child(root, Node::new("second")).unwrap();
    assert_eq!(first.index(), second.index(), "the slot is reused");
    assert_ne!(
        first.generation(),
        second.generation(),
        "the generation advances"
    );
    assert!(matches!(scene.node(first), Err(SceneError::UnknownNode(id)) if id == first));
    assert_eq!(scene.node(second).unwrap().name, "second");
}

#[test]
fn reparenting_without_keeping_world_uses_the_new_parents_frame() {
    let mut scene = Scene::<()>::new();
    let a = scene.add_root(Node::at("a", WorldPos::default()));
    let b = scene.add_root(Node::at(
        "b",
        WorldPos::from_units(Fx::from_int(10), Fx::ZERO),
    ));
    let child = scene
        .add_child(
            a,
            Node::new("child").with_transform(Transform::offset(v(2, 3))),
        )
        .unwrap();
    assert_eq!(
        world_xys(scene.world_transform(child).unwrap()),
        (131072, 196608)
    );
    scene.reparent(child, Some(b), false).unwrap();
    assert_eq!(scene.parent(child).unwrap(), Some(b));
    assert_eq!(scene.children(a).unwrap(), &[]);
    assert_eq!(scene.children(b).unwrap(), &[child]);
    assert_eq!(
        world_xys(scene.world_transform(child).unwrap()),
        (786432, 196608)
    );
}

#[test]
fn reparenting_while_keeping_world_rewrites_the_local_transform() {
    let mut scene = Scene::<()>::new();
    let a = scene.add_root(Node::at(
        "a",
        WorldPos::from_units(Fx::from_int(5), Fx::from_int(2)),
    ));
    let b = scene.add_root(Node::at(
        "b",
        WorldPos::from_units(Fx::from_int(20), Fx::from_int(-4)),
    ));
    let child = scene
        .add_child(
            a,
            Node::new("child").with_transform(Transform::offset(v(3, 4))),
        )
        .unwrap();
    let before = scene.world_transform(child).unwrap();
    scene.reparent(child, Some(b), true).unwrap();
    let after = scene.world_transform(child).unwrap();
    assert_eq!(after, before);
    assert!(matches!(
        scene.node(child).unwrap().transform.position,
        scene::Position::Offset(_)
    ));
    scene.reparent(child, None, true).unwrap();
    assert_eq!(scene.world_transform(child).unwrap(), before);
    assert_eq!(scene.roots(), &[a, b, child]);
    let node = scene.node(child).unwrap();
    assert!(matches!(node.transform.position, scene::Position::World(_)));
}

#[test]
fn a_cycle_is_refused_without_changing_the_graph() {
    let mut scene = Scene::<()>::new();
    let root = scene.add_root(Node::new("root"));
    let middle = scene.add_child(root, Node::new("middle")).unwrap();
    let leaf = scene.add_child(middle, Node::new("leaf")).unwrap();
    assert!(matches!(
        scene.reparent(root, Some(leaf), false),
        Err(SceneError::Cycle(..))
    ));
    assert!(matches!(
        scene.reparent(middle, Some(middle), false),
        Err(SceneError::Cycle(..))
    ));
    assert_eq!(scene.parent(root).unwrap(), None);
    assert_eq!(scene.parent(middle).unwrap(), Some(root));
    assert_eq!(scene.children(middle).unwrap(), &[leaf]);
}

#[test]
fn sibling_order_and_depth_first_traversal_are_fixed() {
    let mut scene = Scene::<()>::new();
    let root = scene.add_root(Node::new("root"));
    let a = scene.add_child(root, Node::new("a")).unwrap();
    let b = scene.add_child(root, Node::new("b")).unwrap();
    let c = scene.add_child(root, Node::new("c")).unwrap();
    let a1 = scene.add_child(a, Node::new("a1")).unwrap();
    let b1 = scene.add_child(b, Node::new("b1")).unwrap();
    assert_eq!(scene.children(root).unwrap(), &[a, b, c]);
    assert_eq!(
        scene.iter_ids().collect::<Vec<_>>(),
        vec![root, a, a1, b, b1, c]
    );
    scene.reorder(c, 0).unwrap();
    assert_eq!(scene.children(root).unwrap(), &[c, a, b]);
    scene.reorder(a, 2).unwrap();
    assert_eq!(scene.children(root).unwrap(), &[c, b, a]);
    assert!(matches!(
        scene.reorder(a, 3),
        Err(SceneError::BadIndex { .. })
    ));
    let d = scene.add_child(root, Node::new("d")).unwrap();
    scene.reparent_at(d, Some(root), Some(1), false).unwrap();
    assert_eq!(scene.children(root).unwrap(), &[c, d, b, a]);
}

#[test]
fn removing_a_node_removes_its_whole_subtree() {
    let mut scene = Scene::<()>::new();
    let root = scene.add_root(Node::new("root"));
    let branch = scene.add_child(root, Node::new("branch")).unwrap();
    let leaf = scene.add_child(branch, Node::new("leaf")).unwrap();
    let keep = scene.add_child(root, Node::new("keep")).unwrap();
    assert_eq!(scene.len(), 4);
    scene.remove(branch).unwrap();
    assert_eq!(scene.len(), 2);
    assert_eq!(scene.children(root).unwrap(), &[keep]);
    assert!(scene.node(branch).is_err());
    assert!(scene.node(leaf).is_err());
    assert_eq!(scene.iter_ids().collect::<Vec<_>>(), vec![root, keep]);
}

#[test]
fn names_and_paths_resolve_in_depth_first_order() {
    let mut scene = Scene::<()>::new();
    let player = scene.add_root(Node::new("player"));
    let arm = scene.add_child(player, Node::new("arm")).unwrap();
    let hand = scene.add_child(arm, Node::new("hand")).unwrap();
    let other = scene.add_child(player, Node::new("other")).unwrap();
    assert_eq!(scene.find("hand"), Some(hand));
    assert_eq!(scene.find("missing"), None);
    assert_eq!(scene.find_path("player").unwrap(), player);
    assert_eq!(scene.find_path("player/arm/hand").unwrap(), hand);
    assert_eq!(scene.find_path("player/other").unwrap(), other);
    assert!(matches!(
        scene.find_path("player/missing"),
        Err(SceneError::PathNotFound(_))
    ));
    assert!(matches!(
        scene.find_path("player//arm"),
        Err(SceneError::BadPath(_))
    ));
    assert!(matches!(
        scene.find_path("/player"),
        Err(SceneError::BadPath(_))
    ));
    assert!(matches!(scene.find_path(""), Err(SceneError::BadPath(_))));
}
