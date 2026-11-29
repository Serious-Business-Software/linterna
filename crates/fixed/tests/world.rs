use fixed::{Fx, Vec2Fx, WorldPos};

#[test]
fn negative_rebases_left_with_positive_local() {
    let p = WorldPos {
        chunk: [0, 0],
        local: [Fx(-1), Fx(0)],
    }
    .rebase();
    assert_eq!(p.chunk, [-1, 0]);
    assert_eq!(p.local[0], Fx((1 << 26) - 1));
}

#[test]
fn offset_crosses_chunks() {
    let p = WorldPos::from_units(Fx::from_int(1023), Fx::ZERO)
        .offset(Vec2Fx::new(Fx::from_int(2), Fx::ZERO));
    assert_eq!(p.chunk, [1, 0]);
    assert_eq!(p.local[0], Fx::from_int(1));
}

#[test]
fn delta_across_chunks_and_clamped() {
    let a = WorldPos::from_units(Fx::from_int(1020), Fx::ZERO);
    let b = WorldPos::from_units(Fx::from_int(1030), Fx::ZERO);
    assert_eq!(a.delta_to(b).x, Fx::from_int(10));
    let far = WorldPos {
        chunk: [100, 0],
        local: [Fx::ZERO; 2],
    };
    assert_eq!(WorldPos::default().delta_to(far).x, Fx::from_int(15 * 1024));
}
