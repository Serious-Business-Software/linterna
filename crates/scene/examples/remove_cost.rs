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
use scene::{Node, Scene};
fn main() {
    for n in [256, 1024, 4096] {
        let mut s = Scene::new();
        let root = s.add_root(Node::new("root"));
        for i in 0..n {
            let id = s.add_child(root, Node::new("child")).unwrap();
            s.components_mut().insert(id, [i as u64; 16]);
        }
        let mut copies = (0..10).map(|_| s.clone()).collect::<Vec<_>>();
        measure(&format!("{n} children"), || {
            let mut s = copies.pop().unwrap();
            s.remove(root).unwrap();
            s
        });
    }
}
