use fixed::{CHUNK_SHIFT, Fx, MAX_CHUNK_DELTA, Vec3Fx, WorldPos, WorldPos3};

#[test]
fn world3_negative_rebase_and_ground_roundtrip() {
    let p2 = WorldPos::from_units(Fx::ratio(-1025, 4), Fx::ratio(4099, 2));
    let elev = Fx::ratio(-15, 2);
    let p3 = p2.to_3d(elev);
    assert!(p3.local.iter().all(|c| c.raw() >= 0 && c.raw() < (1 << 26)));
    let (back2, back_elev) = p3.ground_2d();
    assert_eq!(back2, p2);
    assert_eq!(back_elev, elev);
    // 2D +Y (north) maps to 3D -Z.
    let north = WorldPos::from_units(Fx::ZERO, Fx::from_int(5)).to_3d(Fx::ZERO);
    assert_eq!(
        WorldPos3::ORIGIN.delta_to(north),
        Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::from_int(-5))
    );
}

#[test]
fn world3_delta_raw_retains_precision_across_many_chunks() {
    let a = WorldPos3 {
        chunk: [100_000, -50, 200_000],
        local: [Fx::ONE, Fx::ZERO, Fx::ratio(1, 4)],
    };
    let b = a.offset(Vec3Fx::new(
        Fx::ratio(3, 8),
        Fx::from_int(-2),
        Fx::ratio(-5, 8),
    ));
    assert_eq!(
        a.delta_raw(b),
        [
            Fx::ratio(3, 8).raw() as i64,
            Fx::from_int(-2).raw() as i64,
            Fx::ratio(-5, 8).raw() as i64,
        ]
    );
}

#[test]
fn world3_multi_chunk_elevation_and_negative_roundtrip() {
    for elev in [
        Fx::from_int(2050),
        Fx::from_int(-2050),
        Fx(i32::MIN),
        Fx(i32::MAX),
    ] {
        let p2 = WorldPos::from_units(Fx::ratio(-3075, 4), Fx::ratio(-5123, 8));
        let p3 = p2.to_3d(elev);
        assert!(p3.local.iter().all(|c| c.raw() >= 0 && c.raw() < (1 << 26)));
        let (back2, back_elev) = p3.ground_2d();
        assert_eq!(back2, p2);
        assert_eq!(back_elev, elev);
    }
}

#[test]
fn world3_delta_clamps_to_max_chunk_delta_and_operators_match() {
    let a = WorldPos3::from_units(Fx::from_int(1), Fx::from_int(2), Fx::from_int(3));
    let step = Vec3Fx::new(Fx::from_int(-1025), Fx::from_int(2050), Fx::ratio(-1, 4));
    let mut b = a + step;
    assert_eq!(b - a, step);
    assert_eq!(a.delta_to(b), step);
    b -= step;
    assert_eq!(b, a);
    b += step;
    assert_eq!(b, a.offset(step));

    let far = WorldPos3 {
        chunk: [40, -40, 20],
        local: [Fx::ZERO, Fx::ZERO, Fx::ZERO],
    };
    let delta = WorldPos3::ORIGIN.delta_to(far);
    assert_eq!(delta.x.raw(), MAX_CHUNK_DELTA << CHUNK_SHIFT);
    assert_eq!(delta.y.raw(), -(MAX_CHUNK_DELTA << CHUNK_SHIFT));
    assert_eq!(delta.z.raw(), MAX_CHUNK_DELTA << CHUNK_SHIFT);
}
