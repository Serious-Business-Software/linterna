//! Hit stop and slow motion count exact ticks, and overlapping calls follow the documented rules.

use fixed::StateHash;
use game::{StateHasher, TimeScale};

/// Which of the next `n` ticks run the update, as a string of `R` (runs) and `.` (skipped).
fn pattern(time: &mut TimeScale, n: usize) -> String {
    (0..n)
        .map(|_| if time.tick() { 'R' } else { '.' })
        .collect()
}

fn hash(time: &TimeScale) -> StateHash {
    let mut h = StateHasher::new();
    time.hash_into(&mut h);
    h.finish()
}

#[test]
fn an_idle_time_scale_runs_every_tick() {
    let mut time = TimeScale::default();
    assert_eq!(pattern(&mut time, 5), "RRRRR");
    assert_eq!(time.updates(), 5);
    assert!(!time.frozen());
}

#[test]
fn a_hit_stop_freezes_exactly_its_ticks() {
    let mut time = TimeScale::default();
    time.hit_stop(4);
    assert!(time.frozen());
    assert_eq!(time.hit_stop_left(), 4);
    assert_eq!(pattern(&mut time, 6), "....RR");
    assert_eq!(time.updates(), 2);
    assert!(!time.frozen());

    time.hit_stop(0);
    assert_eq!(pattern(&mut time, 2), "RR");
}

#[test]
fn a_new_hit_stop_extends_rather_than_stacks() {
    let mut time = TimeScale::default();
    time.hit_stop(5);
    assert_eq!(pattern(&mut time, 2), "..");
    // Three left; a shorter hit stop does not add to it.
    time.hit_stop(2);
    assert_eq!(time.hit_stop_left(), 3);
    // A longer one replaces what is left, it does not add 6 to 3.
    time.hit_stop(6);
    assert_eq!(time.hit_stop_left(), 6);
    assert_eq!(pattern(&mut time, 8), "......RR");
}

#[test]
fn slow_motion_runs_every_kth_tick_starting_with_a_run() {
    let mut time = TimeScale::default();
    time.slow_every(3, 9);
    assert_eq!(time.slow_motion_left(), 9);
    assert_eq!(pattern(&mut time, 12), "R..R..R..RRR");
    assert_eq!(time.updates(), 6);
    assert_eq!(time.slow_motion_left(), 0);

    let mut time = TimeScale::default();
    time.slow_every(4, 10);
    assert_eq!(pattern(&mut time, 12), "R...R...R.RR");
}

#[test]
fn slow_motion_takes_an_integer_ratio() {
    let mut time = TimeScale::default();
    time.slow_motion(2, 3, 12);
    let p = pattern(&mut time, 12);
    assert_eq!(p, "R.RR.RR.RR.R");
    assert_eq!(p.matches('R').count(), 8);

    let mut time = TimeScale::default();
    time.slow_motion(3, 5, 10);
    assert_eq!(pattern(&mut time, 10).matches('R').count(), 6);
}

#[test]
fn a_ratio_of_one_or_more_or_zero_ends_slow_motion() {
    for (updates, per, ticks) in [(3, 3, 9), (4, 3, 9), (0, 3, 9), (1, 3, 0), (1, 0, 9)] {
        let mut time = TimeScale::default();
        time.slow_every(2, 20);
        time.slow_motion(updates, per, ticks);
        assert_eq!(time.slow_motion_left(), 0, "{updates}/{per} for {ticks}");
        assert_eq!(pattern(&mut time, 4), "RRRR", "{updates}/{per} for {ticks}");
    }
}

#[test]
fn a_new_slow_motion_replaces_the_current_one() {
    let mut time = TimeScale::default();
    time.slow_every(2, 20);
    assert_eq!(pattern(&mut time, 3), "R.R");
    time.slow_every(3, 4);
    assert_eq!(time.slow_motion_left(), 4);
    assert_eq!(pattern(&mut time, 6), "R..RRR");
}

#[test]
fn a_hit_stop_pauses_slow_motion_without_using_its_ticks() {
    let mut time = TimeScale::default();
    time.slow_every(2, 6);
    assert_eq!(pattern(&mut time, 2), "R.");
    time.hit_stop(3);
    assert_eq!(pattern(&mut time, 3), "...");
    assert_eq!(time.slow_motion_left(), 4);
    // Slow motion picks up where it stopped.
    assert_eq!(pattern(&mut time, 6), "R.R.RR");
    assert_eq!(time.updates(), 5);
}

#[test]
fn resume_ends_both_at_once() {
    let mut time = TimeScale::default();
    time.slow_every(3, 30);
    time.hit_stop(10);
    time.resume();
    assert!(!time.frozen());
    assert_eq!(time.slow_motion_left(), 0);
    assert_eq!(pattern(&mut time, 3), "RRR");
}

#[test]
fn every_field_is_hashed_and_saved() {
    let mut a = TimeScale::default();
    a.slow_motion(2, 5, 7);
    a.tick();
    let mut variants = vec![a];
    let mut b = a;
    b.hit_stop(1);
    variants.push(b);
    let mut c = a;
    c.tick();
    variants.push(c);
    let mut d = a;
    d.slow_motion(2, 5, 8);
    variants.push(d);
    let mut e = a;
    e.slow_motion(1, 5, 6);
    variants.push(e);
    variants.push(TimeScale::default());
    let hashes: Vec<StateHash> = variants.iter().map(hash).collect();
    for (i, x) in hashes.iter().enumerate() {
        for y in &hashes[i + 1..] {
            assert_ne!(x, y);
        }
    }

    let json = serde_json::to_string(&a).unwrap();
    let back: TimeScale = serde_json::from_str(&json).unwrap();
    assert_eq!(back, a);
    assert_eq!(hash(&back), hash(&a));
}
