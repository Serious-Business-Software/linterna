//! `Rng` is a seeded, integer-only random source for work outside a tick, such as level generation.

use fixed::{Fx, Rng, rand, rand_below};

#[test]
fn the_same_seed_and_stream_give_the_same_draws() {
    let mut a = Rng::new(7);
    let mut b = Rng::new(7);
    let first: Vec<u32> = (0..8).map(|_| a.next_u32()).collect();
    let second: Vec<u32> = (0..8).map(|_| b.next_u32()).collect();
    assert_eq!(first, second);
    assert_eq!(a.draws(), 8);

    let mut other_seed = Rng::new(8);
    assert_ne!(other_seed.next_u32(), first[0]);
    let mut other_stream = Rng::with_stream(7, 1);
    assert_ne!(other_stream.next_u32(), first[0]);
}

#[test]
fn each_draw_is_fixed_rand_of_seed_stream_and_count() {
    let mut rng = Rng::with_stream(42, 3);
    for n in 0..4 {
        assert_eq!(rng.next_u32(), rand(42, 3, n, Rng::SALT));
    }
}

#[test]
fn bounded_draws_stay_in_range() {
    let mut rng = Rng::new(1);
    for _ in 0..500 {
        assert!(rng.below(6) < 6);
        let v = rng.range(-3, 4);
        assert!((-3..4).contains(&v));
        let f = rng.fraction();
        assert!(f >= Fx::ZERO && f < Fx::ONE);
    }
    assert_eq!(rng.below(0), 0);
    assert_eq!(rng.range(5, 5), 5);
    assert_eq!(rng.range(5, 2), 5);
    assert!(!rng.chance(0, 10));
    assert!(rng.chance(10, 10));
    let wide = rng.range(i32::MIN, i32::MAX);
    assert!(wide < i32::MAX);
}

#[test]
fn below_matches_rand_below() {
    let mut a = Rng::new(9);
    let mut b = Rng::new(9);
    for n in [1u32, 2, 10, 1000] {
        assert_eq!(a.below(n), rand_below(b.next_u32(), n));
    }
}

#[test]
fn choose_and_shuffle_are_deterministic() {
    let items = [10, 20, 30, 40, 50];
    let mut a = Rng::new(3);
    let mut b = Rng::new(3);
    assert_eq!(a.choose(&items), b.choose(&items));
    assert!(items.contains(a.choose(&items).unwrap()));
    assert_eq!(a.choose::<i32>(&[]), None);

    let mut x = items;
    let mut y = items;
    let mut ra = Rng::new(11);
    let mut rb = Rng::new(11);
    ra.shuffle(&mut x);
    rb.shuffle(&mut y);
    assert_eq!(x, y);
    let mut sorted = x;
    sorted.sort();
    assert_eq!(sorted, items);
}

#[test]
fn a_saved_rng_resumes_where_it_stopped() {
    let mut rng = Rng::new(5);
    rng.next_u32();
    let saved = rng;
    let mut resumed = Rng::resume(saved.seed(), saved.stream(), saved.draws());
    assert_eq!(resumed, saved);
    assert_eq!(resumed.next_u32(), rng.next_u32());
}
