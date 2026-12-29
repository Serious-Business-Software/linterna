//! Per-instance prefab field overrides, including nested prefabs.

use fixed::Vec2Fx;
use scene::{
    Component, NodeId, NodeMap, Prefab, PrefabInstance, PrefabNode, PrefabOverride, Scene,
    SceneError, Transform,
};

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct Stats {
    label: String,
    health: i32,
    target: Option<NodeId>,
}

impl Component for Stats {
    fn remap_node_ids(&mut self, map: &NodeMap) {
        if let Some(target) = self.target {
            self.target = map.get(target);
        }
    }
}

fn stats(label: &str, health: i32, target: Option<u32>) -> Stats {
    Stats {
        label: label.to_string(),
        health,
        target: target.map(NodeId::from_index),
    }
}

fn offset(x: i32, y: i32) -> Transform {
    Transform::offset(Vec2Fx::new(fixed::Fx::from_int(x), fixed::Fx::from_int(y)))
}

fn tank() -> Prefab<Stats> {
    let root = PrefabNode::new(0, "tank", offset(0, 0))
        .with_component(stats("tank", 100, None))
        .with_child(
            PrefabNode::new(1, "hull", offset(1, 0)).with_component(stats("hull", 50, Some(0))),
        );
    Prefab::new("tank", root)
}

#[test]
fn overrides_are_per_instance_and_merge_component_fields() {
    let mut scene = Scene::<Stats>::new();
    let first = tank()
        .instantiate_with(
            &mut scene,
            &[
                PrefabOverride::new(
                    "tank",
                    serde_json::json!({"z": 5, "component": {"health": 250, "label": "boss"}}),
                ),
                PrefabOverride::new(
                    "tank/hull",
                    serde_json::json!({"component": {"health": 30}}),
                ),
            ],
        )
        .unwrap();
    let second = tank().instantiate(&mut scene).unwrap();
    let first_hull = first.nodes.get(NodeId::from_index(1)).unwrap();
    let second_hull = second.nodes.get(NodeId::from_index(1)).unwrap();

    assert_eq!(scene.node(first.root).unwrap().z, 5);
    let first_stats = scene.component(first.root).unwrap().unwrap();
    assert_eq!(first_stats.label, "boss");
    assert_eq!(first_stats.health, 250);
    let hull_stats = scene.component(first_hull).unwrap().unwrap();
    assert_eq!(hull_stats.health, 30);
    assert_eq!(hull_stats.label, "hull");
    assert_eq!(hull_stats.target, Some(first.root));
    assert_eq!(scene.node(second.root).unwrap().z, 0);
    assert_eq!(scene.component(second.root).unwrap().unwrap().health, 100);
    assert_eq!(scene.component(second_hull).unwrap().unwrap().health, 50);
    assert_eq!(
        scene.component(second_hull).unwrap().unwrap().target,
        Some(second.root)
    );
}

#[test]
fn nested_prefabs_apply_their_own_and_the_outer_overrides() {
    let inner = Prefab::new(
        "turret",
        PrefabNode::new(0, "turret", offset(2, 0))
            .with_component(stats("turret", 20, None))
            .with_child(
                PrefabNode::new(1, "tip", offset(3, 0)).with_component(stats("tip", 5, Some(0))),
            ),
    );
    let outer = Prefab::new(
        "tank",
        PrefabNode::new(0, "tank", offset(0, 0)).with_prefab(
            PrefabInstance::new(inner).with_override(PrefabOverride::new(
                "turret",
                serde_json::json!({"component": {"label": "inner"}}),
            )),
        ),
    );

    let mut scene = Scene::<Stats>::new();
    let ids = outer
        .instantiate_with(
            &mut scene,
            &[PrefabOverride::new(
                "tank/turret/tip",
                serde_json::json!({"component": {"health": 77}}),
            )],
        )
        .unwrap();
    let turret = scene.find_path("tank/turret").unwrap();
    let tip = scene.find_path("tank/turret/tip").unwrap();
    assert_eq!(ids.root, scene.find("tank").unwrap());
    assert_eq!(scene.component(turret).unwrap().unwrap().label, "inner");
    let tip_stats = scene.component(tip).unwrap().unwrap();
    assert_eq!(tip_stats.health, 77);
    assert_eq!(tip_stats.target, Some(turret));

    outer
        .instantiate_with(
            &mut scene,
            &[PrefabOverride::new(
                "tank/turret/tip",
                serde_json::json!({"component": {"health": 4}}),
            )],
        )
        .unwrap();
    let tips: Vec<NodeId> = scene
        .walk()
        .filter(|(_, node)| node.name == "tip")
        .map(|(id, _)| id)
        .collect();
    assert_eq!(tips.len(), 2);
    assert_eq!(scene.component(tips[1]).unwrap().unwrap().health, 4);
    assert_eq!(scene.component(tip).unwrap().unwrap().health, 77);
}

#[test]
fn bad_overrides_name_the_problem() {
    let mut scene = Scene::<Stats>::new();
    let error = tank()
        .instantiate_with(
            &mut scene,
            &[PrefabOverride::new("missing", serde_json::json!({"z": 1}))],
        )
        .unwrap_err();
    assert!(matches!(error, SceneError::PrefabNodeNotFound { .. }));
    assert!(error.to_string().contains("missing"));

    let error = tank()
        .instantiate_with(
            &mut scene,
            &[PrefabOverride::new("tank", serde_json::json!(3))],
        )
        .unwrap_err();
    assert!(matches!(error, SceneError::BadOverride { .. }));
    assert!(error.to_string().contains("object"));

    let error = tank()
        .instantiate_with(
            &mut scene,
            &[PrefabOverride::new(
                "tank",
                serde_json::json!({"z": "high"}),
            )],
        )
        .unwrap_err();
    assert!(matches!(error, SceneError::BadOverride { .. }));
    assert!(error.to_string().contains("tank"));
}

#[test]
fn parent_override_preserves_unpatched_child_data() {
    #[derive(Clone, serde::Serialize, serde::Deserialize)]
    struct Data {
        #[serde(skip)]
        runtime_value: u32,
    }
    impl Component for Data {}
    let child = PrefabNode::new(1, "child", Transform::default())
        .with_component(Data { runtime_value: 42 });
    let prefab = Prefab::new(
        "tree",
        PrefabNode::new(0, "tree", Transform::default()).with_child(child),
    );
    let mut scene = Scene::new();
    let ids = prefab
        .instantiate_with(
            &mut scene,
            &[
                PrefabOverride::new("tree", serde_json::json!({"z":2})),
                PrefabOverride::new("tree", serde_json::json!({"enabled":false})),
            ],
        )
        .unwrap();
    let child = ids.nodes.get(NodeId::from_index(1)).unwrap();
    assert_eq!(scene.component(child).unwrap().unwrap().runtime_value, 42);
}

#[test]
fn explicit_children_override_replaces_the_list() {
    let mut scene = Scene::new();
    let ids = tank()
        .instantiate_with(
            &mut scene,
            &[
                PrefabOverride::new("tank", serde_json::json!({"children":[]})),
                PrefabOverride::new("tank", serde_json::json!({"z":3})),
            ],
        )
        .unwrap();
    assert!(scene.children(ids.root).unwrap().is_empty());
    assert_eq!(scene.node(ids.root).unwrap().z, 3);
    assert_eq!(scene.len(), 1);
}
