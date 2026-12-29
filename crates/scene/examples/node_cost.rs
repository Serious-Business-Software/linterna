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
    for n in [1000, 4000, 8000] {
        measure(&format!("{n} roots"), || {
            let mut s = Scene::<()>::new();
            for _ in 0..n {
                s.add_root(Node::new(""));
            }
            s
        });
    }
    let mut s = Scene::<()>::new();
    let mut ids = vec![];
    for i in 0..4096 {
        ids.push(if i % 256 == 0 {
            s.add_root(Node::new(""))
        } else {
            s.add_child(ids[i - 1], Node::new("")).unwrap()
        });
    }
    measure("4096 edits and poses", || {
        for &id in &ids {
            s.node_mut(id).unwrap().z += 1;
        }
        for &id in &ids {
            black_box(s.world_transform(id).unwrap());
        }
    });
}
