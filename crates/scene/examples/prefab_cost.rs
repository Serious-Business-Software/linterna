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
use scene::{Component, Prefab, PrefabInstance, PrefabNode, Scene, Transform};
use serde::{Deserialize, Serialize};
#[derive(Clone, Serialize, Deserialize)]
struct Item(Vec<u32>);
impl Component for Item {}
fn main() {
    for depth in [1, 8, 32] {
        let node =
            || PrefabNode::new(0, "root", Transform::default()).with_component(Item(vec![1; 32]));
        let mut prefab = Prefab::new("leaf", node());
        for _ in 1..depth {
            prefab = Prefab::new("layer", node().with_prefab(PrefabInstance::new(prefab)));
        }
        measure(&format!("{depth} levels x100"), || {
            for _ in 0..100 {
                let mut scene = Scene::new();
                black_box(prefab.instantiate(&mut scene).unwrap());
                black_box(scene);
            }
        });
    }
}
