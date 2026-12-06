//! Prefab instancing gives fresh ids, remaps internal references and nests.

use fixed::{Angle, Fx, Vec2Fx, WorldPos};
use scene::{
    Component, Node, NodeId, NodeMap, Prefab, PrefabChild, PrefabInstance, PrefabNode, Scene,
    SceneError, Transform,
};

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct Link {
    label: String,
    target: Option<NodeId>,
}

impl Component for Link {
    fn remap_node_ids(&mut self, map: &NodeMap) {
        if let Some(target) = self.target {
            self.target = map.get(target);
        }
    }
}

fn v(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

fn link(label: &str, target: Option<u32>) -> Link {
    Link {
        label: label.to_string(),
        target: target.map(NodeId::from_index),
    }
}

fn arm() -> Prefab<Link> {
    let root = PrefabNode::new(0, "arm", Transform::offset(v(2, 0)))
        .with_component(link("root", Some(2)))
        .with_child(
            PrefabNode::new(1, "hand", Transform::offset(v(3, 0)))
                .with_component(link("hand", Some(0))),
        )
        .with_child(
            PrefabNode::new(2, "tip", Transform::offset(v(4, 0))).with_component(link("tip", None)),
        );
    Prefab::new("arm", root)
}

#[test]
fn instantiation_allocates_fresh_ids_and_remaps_sibling_references() {
    let prefab = arm();
    let mut scene = Scene::<Link>::new();
    let first = prefab.instantiate(&mut scene).unwrap();
    let second = prefab.instantiate(&mut scene).unwrap();
    assert_ne!(first.root, second.root);
    assert_ne!(
        first.nodes.get(NodeId::from_index(2)).unwrap(),
        second.nodes.get(NodeId::from_index(2)).unwrap()
    );

    let first_hand = first.nodes.get(NodeId::from_index(1)).unwrap();
    let first_tip = first.nodes.get(NodeId::from_index(2)).unwrap();
    let first_root = first.root;
    assert_eq!(
        scene.component(first_root).unwrap().unwrap().target,
        Some(first_tip)
    );
    assert_eq!(
        scene.component(first_hand).unwrap().unwrap().target,
        Some(first_root)
    );
    assert_eq!(scene.find("arm"), Some(first_root));
    assert_eq!(scene.find_path("arm/hand").unwrap(), first_hand);
    assert_eq!(
        scene.world_transform(first_tip).unwrap().position,
        WorldPos::from_units(Fx::from_int(6), Fx::ZERO)
    );
}

#[test]
fn a_prefab_can_land_under_a_parent_with_a_local_transform() {
    let mut scene = Scene::<Link>::new();
    let parent = scene.add_root(
        Node::at("tank", WorldPos::from_units(Fx::from_int(10), Fx::ZERO))
            .with_rotation(Angle::QUARTER_TURN),
    );
    let ids = arm().instantiate_at(&mut scene, Some(parent)).unwrap();
    let tip = ids.nodes.get(NodeId::from_index(2)).unwrap();
    let world = scene.world_transform(tip).unwrap().position;
    assert_eq!(
        world,
        WorldPos::from_units(Fx::from_int(10), Fx::from_int(6))
    );
    assert_eq!(scene.parent(ids.root).unwrap(), Some(parent));
    assert_eq!(scene.children(parent).unwrap(), &[ids.root]);
}

#[test]
fn nested_prefabs_instantiate_with_their_own_remap() {
    let inner = Prefab::new(
        "turret",
        PrefabNode::new(0, "turret", Transform::offset(v(2, 0))).with_child(
            PrefabNode::new(1, "tip", Transform::offset(v(3, 0)))
                .with_component(link("tip", Some(0))),
        ),
    );
    let outer = Prefab::new(
        "tank",
        PrefabNode::new(0, "tank", Transform::offset(v(1, 0)))
            .with_prefab(PrefabInstance::new(inner)),
    );
    let mut scene = Scene::<Link>::new();
    let ids = outer.instantiate(&mut scene).unwrap();
    let turret = scene.find_path("tank/turret").unwrap();
    let tip = scene.find_path("tank/turret/tip").unwrap();
    assert_ne!(ids.root, turret);
    assert_eq!(scene.component(tip).unwrap().unwrap().target, Some(turret));
    assert_eq!(
        scene.world_transform(tip).unwrap().position,
        WorldPos::from_units(Fx::from_int(6), Fx::ZERO)
    );

    let second = outer.instantiate(&mut scene).unwrap();
    let second_tip = scene
        .walk()
        .filter(|(_, n)| n.name == "tip")
        .nth(1)
        .unwrap()
        .0;
    assert_ne!(tip, second_tip);
    let second_turret = scene.parent(second_tip).unwrap().unwrap();
    assert_eq!(
        scene.component(second_tip).unwrap().unwrap().target,
        Some(second_turret)
    );
    assert_ne!(second.root, ids.root);
}

#[test]
fn prefab_json_round_trips_and_duplicate_local_ids_are_errors() {
    let text = arm().to_json().unwrap();
    let back = Prefab::<Link>::from_json(&text).unwrap();
    assert_eq!(back, arm());
    let mut scene = Scene::<Link>::new();
    back.instantiate(&mut scene).unwrap();
    assert!(scene.find("tip").is_some());

    let duplicate = Prefab::new(
        "bad",
        PrefabNode::new(0, "root", Transform::default()).with_child(PrefabNode::new(
            0,
            "again",
            Transform::default(),
        )),
    );
    let mut scene = Scene::<Link>::new();
    assert!(matches!(
        duplicate.instantiate(&mut scene),
        Err(SceneError::DuplicatePrefabId(0))
    ));
}

#[test]
fn child_order_in_a_prefab_is_the_scene_child_order() {
    let prefab = Prefab::new(
        "ordered",
        PrefabNode::new(0, "root", Transform::default())
            .with_child(PrefabNode::new(1, "a", Transform::default()))
            .with_child(PrefabNode::new(2, "b", Transform::default()))
            .with_child(PrefabNode::new(3, "c", Transform::default())),
    );
    let mut scene = Scene::<Link>::new();
    let ids = prefab.instantiate(&mut scene).unwrap();
    let names: Vec<&str> = scene
        .children(ids.root)
        .unwrap()
        .iter()
        .map(|id| scene.node(*id).unwrap().name.as_str())
        .collect();
    assert_eq!(names, ["a", "b", "c"]);
    assert!(matches!(prefab.root.children[0], PrefabChild::Node(_)));
}
