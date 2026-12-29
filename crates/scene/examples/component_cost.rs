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
use scene::{ComponentStore, NodeId};
fn main() {
    for n in [1024, 16384, 65536] {
        measure(&format!("{n} insert"), || {
            let mut s = ComponentStore::new();
            for i in 0..n {
                s.insert(NodeId::new(i, 1), i);
            }
            s
        });
        let mut s = ComponentStore::new();
        for i in 0..n {
            s.insert(NodeId::new(i, 1), i);
        }
        measure(&format!("{n} replace"), || {
            for i in 0..n {
                black_box(s.insert(NodeId::new(i, 1), i));
            }
        });
    }
}
