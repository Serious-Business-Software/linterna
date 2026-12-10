//! The prelude gives games `TimeScale`, and it hashes through `HashState` like the rest of a game's state.

use linterna::prelude::*;

#[test]
fn the_prelude_has_hit_stop_and_slow_motion() {
    let mut time = TimeScale::default();
    time.hit_stop(2);
    time.slow_every(2, 4);
    let runs: Vec<bool> = (0..7).map(|_| time.tick()).collect();
    assert_eq!(runs, [false, false, true, false, true, false, true]);
    assert_eq!(time.updates(), 3);

    let mut a = StateHasher::new();
    a.write(&time);
    let mut b = StateHasher::new();
    time.hash_into(&mut b);
    assert_eq!(a.finish(), b.finish());
}
