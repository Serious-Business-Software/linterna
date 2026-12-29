use std::{hint::black_box, time::Instant};
fn measure<T>(label: &str, mut f: impl FnMut() -> T) {
    black_box(f());
    let mut times = [0u128; 9];
    for t in &mut times {
        let s = Instant::now();
        black_box(f());
        *t = s.elapsed().as_nanos();
    }
    times.sort_unstable();
    println!("{label} {} ns", times[4]);
}
use scene::{Prefab, PrefabNode, PrefabOverride, Scene, Transform};
fn main() {
    for n in [128, 512, 2048] {
        let mut root = PrefabNode::new(0, "root", Transform::default()).with_component(1u32);
        for i in 1..=n {
            root = root
                .with_child(PrefabNode::new(i, "child", Transform::default()).with_component(i));
        }
        let prefab = Prefab::new("p", root);
        for (name, id) in [("leaf", 1), ("root", 0)] {
            let over = PrefabOverride::new(id.to_string(), serde_json::json!({"z":2}));
            measure(&format!("patch {name} {n}"), || {
                let mut s = Scene::new();
                let ids = prefab
                    .instantiate_with(&mut s, std::slice::from_ref(&over))
                    .unwrap();
                assert_eq!(s.len(), (n + 1) as usize);
                assert_eq!(s.node(ids.root).unwrap().z, if id == 0 { 2 } else { 0 });
                s
            });
        }
    }
}
