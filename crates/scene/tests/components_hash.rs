//! Typed components, deterministic iteration, serde round trips and state hashes.

use fixed::{Fx, Vec2Fx, WorldPos};
use game::StateHasher;
use scene::{Component, Node, NodeId, Scene, Transform};

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct Part {
    label: String,
    amount: i32,
    target: Option<NodeId>,
}

impl Component for Part {}

fn v(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

fn part(label: &str, amount: i32, target: Option<NodeId>) -> Part {
    Part {
        label: label.to_string(),
        amount,
        target,
    }
}

fn sample() -> (Scene<Part>, NodeId, NodeId) {
    let mut scene = Scene::<Part>::new();
    let root = scene.add_root(
        Node::at(
            "root",
            WorldPos::from_units(Fx::from_int(5), Fx::from_int(1)),
        )
        .with_z(2),
    );
    let arm = scene
        .add_child(
            root,
            Node::new("arm").with_transform(Transform::offset(v(2, 0))),
        )
        .unwrap();
    let hand = scene
        .add_child(
            arm,
            Node::new("hand").with_transform(Transform::offset(v(3, 0))),
        )
        .unwrap();
    let hole = scene.add_child(root, Node::new("hole")).unwrap();
    scene.remove(hole).unwrap();
    scene
        .set_component(root, part("root", 1, Some(arm)))
        .unwrap();
    scene
        .set_component(hand, part("hand", 3, Some(arm)))
        .unwrap();
    scene.set_component(arm, part("arm", 2, None)).unwrap();
    (scene, root, hand)
}

#[test]
fn components_iterate_in_node_id_order_not_insertion_order() {
    let (mut scene, root, hand) = sample();
    let ids: Vec<NodeId> = scene.components().iter().map(|(id, _)| id).collect();
    let mut sorted = ids.clone();
    sorted.sort();
    assert_eq!(ids, sorted);
    assert_eq!(scene.component(hand).unwrap().unwrap().label, "hand");

    scene.component_mut(root).unwrap().unwrap().amount = 9;
    assert_eq!(scene.component(root).unwrap().unwrap().amount, 9);
    let replaced = scene
        .set_component(root, part("root", 10, None))
        .unwrap()
        .unwrap();
    assert_eq!(replaced.amount, 9);
    assert_eq!(scene.remove_component(root).unwrap().unwrap().label, "root");
    assert_eq!(scene.component(root).unwrap(), None);
}

#[test]
fn removing_a_node_removes_its_component() {
    let (mut scene, _root, hand) = sample();
    let arm = scene.parent(hand).unwrap().unwrap();
    scene.remove(arm).unwrap();
    assert!(scene.component(arm).is_err());
    assert_eq!(scene.components().len(), 1);
}

#[test]
fn serde_round_trip_keeps_hash_world_transforms_and_next_ids() {
    let (mut scene, root, hand) = sample();
    for id in scene.iter_ids().collect::<Vec<_>>() {
        scene.world_transform(id).unwrap();
    }
    let before_world = scene.world_transform(hand).unwrap();
    let text = serde_json::to_string(&scene).unwrap();
    let mut restored: Scene<Part> = serde_json::from_str(&text).unwrap();
    assert_eq!(serde_json::to_string(&restored).unwrap(), text);
    assert_eq!(restored.state_hash(), scene.state_hash());
    assert_eq!(restored.world_transform(hand).unwrap(), before_world);
    assert_eq!(
        restored.components().iter().count(),
        scene.components().iter().count()
    );

    let left = scene.add_child(root, Node::new("next")).unwrap();
    let right = restored.add_child(root, Node::new("next")).unwrap();
    assert_eq!(left, right, "the next id matches after restore");
    assert_eq!(restored.state_hash(), scene.state_hash());
}

#[test]
fn the_hash_ignores_world_caches_but_covers_components_and_edits() {
    let (mut scene, root, hand) = sample();
    let cold = scene.state_hash();
    for id in scene.iter_ids().collect::<Vec<_>>() {
        scene.world_transform(id).unwrap();
    }
    assert_eq!(scene.state_hash(), cold, "cached transforms are not state");
    scene.node_mut(hand).unwrap().transform = Transform::offset(v(9, 0));
    assert_ne!(scene.state_hash(), cold, "a local transform is state");
    let changed = scene.state_hash();
    scene.component_mut(root).unwrap().unwrap().amount += 1;
    assert_ne!(scene.state_hash(), changed, "a component is state");
    let mut hasher = StateHasher::new();
    scene.write_hash(&mut hasher);
    assert_eq!(hasher.finish(), scene.state_hash());
}
