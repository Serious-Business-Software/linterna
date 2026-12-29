use scene::{Component, Prefab, PrefabNode, PrefabOverride, Scene, Transform};
use serde::{Deserialize, Serialize};
#[test]
fn unmodified_instances_own_independent_component_data() {
    #[derive(Clone, Serialize, Deserialize)]
    struct Item(Vec<u32>);
    impl Component for Item {}
    let prefab = Prefab::new(
        "test",
        PrefabNode::new(1, "root", Transform::default()).with_component(Item(vec![1])),
    );
    let mut scene = Scene::new();
    let a = prefab.instantiate(&mut scene).unwrap();
    scene.component_mut(a.root).unwrap().unwrap().0.push(2);
    let patch = PrefabOverride::new("root", serde_json::json!({"component":[3]}));
    let b = prefab.instantiate_with(&mut scene, &[patch]).unwrap();
    let c = prefab.instantiate(&mut scene).unwrap();
    assert_eq!(scene.component(a.root).unwrap().unwrap().0, [1, 2]);
    assert_eq!(scene.component(b.root).unwrap().unwrap().0, [3]);
    assert_eq!(scene.component(c.root).unwrap().unwrap().0, [1]);
}
