//! Small and fast 3D shapes swept against narrow and very wide floors, tilted slabs, degenerate hulls, and extreme coordinates.

use fixed::{Angle, Fx, QuatFx, Vec3Fx, rand, rand_below};
use geom3d::{CastHit3, Convex3, cast_convex3};

fn floor_of(half_width: i32) -> Convex3 {
    let wide = Fx::from_int(half_width);
    Convex3::Box3 {
        half_extents: Vec3Fx::new(wide, Fx::ONE, wide),
    }
}

fn floor() -> Convex3 {
    floor_of(900)
}

fn raw(v: [i32; 3]) -> Vec3Fx {
    Vec3Fx::new(Fx(v[0]), Fx(v[1]), Fx(v[2]))
}

/// The hit of `shape` with a 1,800 by 1,800 floor at the origin.
fn fall(shape: &Convex3, from: [i32; 3], turned: [i32; 4], by: [i32; 3]) -> Option<CastHit3> {
    let [x, y, z, w] = turned;
    let turned = QuatFx::from_q30_normalized(x, y, z, w);
    cast_convex3(
        shape,
        raw(from),
        turned,
        raw(by),
        &floor(),
        Vec3Fx::ZERO,
        QuatFx::IDENTITY,
    )
}

const STRAIGHT: [i32; 4] = [0, 0, 0, 1 << 30];

#[test]
fn casts_that_divided_by_zero_end() {
    let capsule = |half_height, radius| Convex3::CapsuleY {
        half_height: Fx(half_height),
        radius: Fx(radius),
    };
    let cases = [
        (
            capsule(33_423, 93_716),
            [-8_149, 199_185, 265_576],
            [14_831_055, 1_876_646, 34_064_721, 1_073_097_208],
            [-463, 146, 195],
        ),
        (
            capsule(55_705, 91_750),
            [737_935, 225_633, 525_598],
            STRAIGHT,
            [0, -13_390, 0],
        ),
        (
            capsule(96_337, 68_157),
            [400_524, 235_856, 263_470],
            [-92_479_992, -87_283_795, 49_064_915, 1_065_055_458],
            [-162, 1_423, -341],
        ),
    ];
    for (shape, from, turned, by) in cases {
        let hit = fall(&shape, from, turned, by);
        // None of them is further from the floor than it moves, and only the second one moves down.
        assert_eq!(hit.is_some(), by[1] < 0, "{shape:?}: {hit:?}");
    }
    // The floor that rises to a shape at rest.
    for (shape, from, turned, by) in [
        (
            capsule(74_055, 67_502),
            [207_093, -220_541, -47_841],
            STRAIGHT,
            17_394,
        ),
        (
            Convex3::Sphere { radius: Fx(61_603) },
            [224_133, -138_001, 206_438],
            [0, 654_963_284, 0, 850_849_341],
            13_138,
        ),
    ] {
        let [x, y, z, w] = turned;
        let turned = QuatFx::from_q30_normalized(x, y, z, w);
        let hit = cast_convex3(
            &floor(),
            raw(from),
            turned,
            raw([0, by, 0]),
            &shape,
            Vec3Fx::ZERO,
            QuatFx::IDENTITY,
        );
        assert!(hit.is_some(), "{shape:?}");
    }
}

#[test]
fn small_shapes_land_where_the_floor_is() {
    let mut landed = 0;
    for seed in 0..20_000 {
        let number = |n, most| rand_below(rand(seed, 1, n, 5), most) as i32;
        let (radius, half_height) = (Fx(20_000 + number(0, 90_000)), Fx(number(1, 100_000)));
        let (shape, low) = if seed % 2 == 0 {
            (Convex3::Sphere { radius }, radius)
        } else {
            let shape = Convex3::CapsuleY {
                half_height,
                radius,
            };
            (shape, half_height.add(radius))
        };
        // Up to 40 units to either side, a gap of a hundredth to half a unit, and a fall of more or less than the gap.
        let side = |n| number(n, 80 << 16) - (40 << 16);
        let gap = 655 + number(4, 32_768);
        let down = 1 + number(5, 65_536);
        let from = [side(2), Fx::ONE.add(low).raw() + gap, side(3)];
        let turn = QuatFx::from_axis_angle(Vec3Fx::Y, Angle(rand(seed, 1, 6, 5)));
        let hit = fall(&shape, from, turn.components_q30(), [0, -down, 0]);
        let what = format!("{seed}: {shape:?}, gap {gap}, down {down}, {hit:?}");
        if down < gap - 400 {
            assert!(hit.is_none(), "{what}");
        } else if down > gap + 400 {
            let hit = hit.expect(&what);
            let fallen = (i64::from(hit.fraction.raw()) * i64::from(down)) >> 16;
            assert!((fallen - i64::from(gap)).abs() < 400, "{what}");
            assert!(hit.normal.y > Fx::ratio(99, 100), "{what}");
            landed += 1;
        }
    }
    assert!(landed > 5_000, "{landed}");
}

#[test]
fn spheres_capsules_and_boxes_land_at_every_floor_width() {
    for half_width in [5, 20, 50, 100, 200, 300, 450, 900, 2_000] {
        let slab = floor_of(half_width);
        let reach = (half_width.min(40) - 3).max(1) * 2;
        for kind in 0..3 {
            let mut landed = 0;
            for seed in 0..1_200 {
                let num = |i, m| rand_below(rand(seed, 2, i, 7), m) as i32;
                let r = Fx(20_000 + num(0, 90_000));
                let hh = Fx(1_000 + num(1, 100_000));
                let (shape, low) = match kind {
                    0 => (Convex3::Sphere { radius: r }, r),
                    1 => (
                        Convex3::CapsuleY {
                            half_height: hh,
                            radius: r,
                        },
                        hh.add(r),
                    ),
                    _ => (
                        Convex3::Box3 {
                            half_extents: Vec3Fx::new(r, hh, r),
                        },
                        hh,
                    ),
                };
                let side = |i| num(i, (reach as u32) << 16) - (reach << 15);
                let gap = 655 + num(4, 32_768);
                let down = 1 + num(5, 65_536);
                let from = Vec3Fx::new(Fx(side(2)), Fx(65_536 + low.raw() + gap), Fx(side(3)));
                let rot = QuatFx::from_axis_angle(Vec3Fx::Y, Angle(rand(seed, 2, 6, 7)));
                let delta = Vec3Fx::new(Fx::ZERO, Fx(-down), Fx::ZERO);
                let hit = cast_convex3(
                    &shape,
                    from,
                    rot,
                    delta,
                    &slab,
                    Vec3Fx::ZERO,
                    QuatFx::IDENTITY,
                );
                let what = format!(
                    "w={half_width} kind={kind} seed={seed} gap={gap} down={down} hit={hit:?}"
                );
                if down < gap - 400 {
                    assert!(hit.is_none(), "{what}");
                } else if down > gap + 400 {
                    let hit = hit.expect(&what);
                    let fallen = (i64::from(hit.fraction.raw()) * i64::from(down)) >> 16;
                    assert!((fallen - i64::from(gap)).abs() <= 400, "{what}");
                    assert!(hit.normal.y >= Fx::ratio(99, 100), "{what}");
                    landed += 1;
                }
            }
            assert!(landed > 700, "w={half_width} kind={kind} landed={landed}");
        }
    }
}

fn support_along(shape: &Convex3, rot: QuatFx, dir_q30: [i32; 3]) -> i64 {
    let lv = rot
        .conjugate()
        .rotate(Vec3Fx::new(Fx(dir_q30[0]), Fx(dir_q30[1]), Fx(dir_q30[2])));
    let p = rot.rotate(shape.support_point([lv.x.raw(), lv.y.raw(), lv.z.raw()]));
    ((i128::from(p.x.raw()) * i128::from(dir_q30[0])
        + i128::from(p.y.raw()) * i128::from(dir_q30[1])
        + i128::from(p.z.raw()) * i128::from(dir_q30[2]))
        >> 30) as i64
}

#[test]
fn fast_and_diagonal_sweeps_hit_rotated_and_thin_wide_floors() {
    for half_width in [300, 900, 2_000] {
        let slab = floor_of(half_width);
        for seed in 0..400 {
            let num = |i, m| rand_below(rand(seed, 3, i, 9), m) as i32;
            let r = Fx(20_000 + num(0, 80_000));
            let hh = Fx(5_000 + num(1, 90_000));
            let shape = match seed % 4 {
                0 => Convex3::Sphere { radius: r },
                1 => Convex3::CapsuleY {
                    half_height: hh,
                    radius: r,
                },
                2 => Convex3::Box3 {
                    half_extents: Vec3Fx::new(r, hh, Fx(15_000 + num(2, 60_000))),
                },
                _ => Convex3::Hull {
                    points: vec![
                        Vec3Fx::new(r.neg(), hh.neg(), r.neg()),
                        Vec3Fx::new(r, hh.neg(), r.neg()),
                        Vec3Fx::new(Fx::ZERO, hh.neg(), r),
                        Vec3Fx::new(Fx::ZERO, hh, Fx::ZERO),
                    ],
                },
            };
            let rot = QuatFx::from_yaw_pitch_roll(
                Angle(rand(seed, 3, 3, 9)),
                Angle(rand(seed, 3, 4, 9)),
                Angle(rand(seed, 3, 5, 9)),
            );
            let floor_rot = QuatFx::from_yaw_pitch_roll(
                Angle(rand(seed, 3, 6, 9)),
                Angle::from_degrees(num(7, 31) - 15),
                Angle::from_degrees(num(8, 31) - 15),
            );
            let floor_pos = Vec3Fx::new(
                Fx::from_int(num(9, 121) - 60),
                Fx::from_int(num(10, 61) - 30),
                Fx::from_int(num(11, 121) - 60),
            );
            let up = floor_rot.rotate(Vec3Fx::Y);
            let right = floor_rot.rotate(Vec3Fx::X);
            let fwd = floor_rot.rotate(Vec3Fx::Z);
            let up_q30 = up.normalize_q30().unwrap();
            let low = support_along(&shape, rot, up_q30.map(|c| -c));
            let fast = 1 + num(12, 120);
            let gap = 1_500 + num(13, (32_768 * fast.min(30)) as u32);
            let down = 1 + num(14, (65_536 * fast) as u32);
            let sx = num(15, 60 << 16) - (30 << 16);
            let sz = num(16, 60 << 16) - (30 << 16);
            let start = floor_pos
                .add_sat(right.scale_sat(Fx(sx)))
                .add_sat(fwd.scale_sat(Fx(sz)))
                .add_sat(up.scale_sat(Fx((65_536 + low + i64::from(gap)) as i32)));
            let drift_x = num(17, 4 << 16) - (2 << 16);
            let drift_z = num(18, 4 << 16) - (2 << 16);
            let delta = up
                .scale_sat(Fx(-down))
                .add_sat(right.scale_sat(Fx(drift_x)))
                .add_sat(fwd.scale_sat(Fx(drift_z)));
            let hit = cast_convex3(&shape, start, rot, delta, &slab, floor_pos, floor_rot);
            let tol = i64::from(500 + (down / 32_768) * 45);
            let what = format!("w={half_width} seed={seed} gap={gap} down={down} hit={hit:?}");
            if i64::from(down) > i64::from(gap) + tol {
                let hit = hit.expect(&what);
                let fallen = (i64::from(hit.fraction.raw()) * i64::from(down)) >> 16;
                assert!((fallen - i64::from(gap)).abs() <= tol, "{what}");
                assert!(
                    (hit.normal.dot_wide(up) >> 16) >= i128::from(Fx::ratio(98, 100).raw()),
                    "{what}"
                );
            } else if i64::from(down) < i64::from(gap) - tol {
                assert!(hit.is_none(), "{what}");
            }
        }
    }

    // A 1 cm sphere dropping 5,000 units across a 4 cm thick, 1,800 unit wide slab must never step over the slab.
    let bullet = Convex3::Sphere {
        radius: Fx::ratio(1, 100),
    };
    let thin_slab = Convex3::Box3 {
        half_extents: Vec3Fx::new(Fx::from_int(900), Fx::ratio(2, 100), Fx::from_int(900)),
    };
    for i in 0..200 {
        let hit = cast_convex3(
            &bullet,
            Vec3Fx::new(
                Fx::from_int(12),
                Fx(100 * 65_536 + i * 37),
                Fx::from_int(-7),
            ),
            QuatFx::IDENTITY,
            Vec3Fx::new(Fx::ZERO, Fx::from_int(-5_000), Fx::ZERO),
            &thin_slab,
            Vec3Fx::ZERO,
            QuatFx::IDENTITY,
        )
        .expect("fast 5000-unit sweep must not step past 4 cm slab");
        assert!(hit.normal.y > Fx::ratio(99, 100));
    }

    // A 100-LSB upward nudge into a wide ceiling lands on the exact fraction without double-stepping.
    let ceiling_hit = cast_convex3(
        &Convex3::Box3 {
            half_extents: Vec3Fx::splat(Fx::ONE),
        },
        Vec3Fx::ZERO,
        QuatFx::IDENTITY,
        Vec3Fx::new(Fx::ZERO, Fx(100), Fx::ZERO),
        &floor(),
        Vec3Fx::new(Fx::ZERO, Fx(2 * 65_536 + 51), Fx::ZERO),
        QuatFx::IDENTITY,
    )
    .expect("upward 100-LSB cast must reach ceiling at 51 LSBs");
    assert_eq!(ceiling_hit.fraction, Fx(33_423));
    assert_eq!(ceiling_hit.normal, Vec3Fx::Y.neg());

    // Starting 2 LSBs above a tilted wide slab and moving away from it must miss rather than report fraction 0.
    let tilt = QuatFx::from_axis_angle(Vec3Fx::Z, Angle::from_degrees(5));
    let up = tilt.rotate(Vec3Fx::Y);
    let jump_away = cast_convex3(
        &Convex3::Sphere { radius: Fx::ONE },
        up.scale_sat(Fx(2 * 65_536 + 2)),
        QuatFx::IDENTITY,
        up.scale_sat(Fx::from_int(5)),
        &floor_of(200),
        Vec3Fx::ZERO,
        tilt,
    );
    assert!(jump_away.is_none(), "{jump_away:?}");

    // Zero-radius point sweeps used by convex raycasts hit a 4,000 unit wide floor cleanly.
    let point_hit = cast_convex3(
        &Convex3::Sphere { radius: Fx::ZERO },
        Vec3Fx::new(Fx::from_int(35), Fx::from_int(5), Fx::from_int(-28)),
        QuatFx::IDENTITY,
        Vec3Fx::new(Fx::ZERO, Fx::from_int(-8), Fx::ZERO),
        &floor_of(2_000),
        Vec3Fx::ZERO,
        QuatFx::IDENTITY,
    )
    .expect("zero-radius point sweep must hit 4000-unit floor at y = 1");
    assert!((point_hit.fraction.raw() - Fx::ratio(1, 2).raw()).abs() <= 4);
    assert_eq!(point_hit.normal, Vec3Fx::Y);
}

#[test]
fn empty_hulls_and_extreme_coordinates_do_not_panic_or_false_hit() {
    let empty = Convex3::Hull { points: Vec::new() };
    let unit = Convex3::Sphere { radius: Fx::ONE };
    assert!(
        cast_convex3(
            &empty,
            Vec3Fx::new(Fx::ZERO, Fx::from_int(2), Fx::ZERO),
            QuatFx::IDENTITY,
            Vec3Fx::new(Fx::ZERO, Fx::from_int(-4), Fx::ZERO),
            &unit,
            Vec3Fx::ZERO,
            QuatFx::IDENTITY,
        )
        .is_none()
    );
    assert!(
        cast_convex3(
            &unit,
            Vec3Fx::new(Fx::ZERO, Fx::from_int(2), Fx::ZERO),
            QuatFx::IDENTITY,
            Vec3Fx::new(Fx::ZERO, Fx::from_int(-4), Fx::ZERO),
            &empty,
            Vec3Fx::ZERO,
            QuatFx::IDENTITY,
        )
        .is_none()
    );

    // Collinear hull points and 30 km wide floors near +/-16 km coordinates must not divide by zero or overflow.
    let rod = Convex3::Hull {
        points: vec![
            Vec3Fx::new(Fx::from_int(-1_000), Fx::ZERO, Fx::ZERO),
            Vec3Fx::ZERO,
            Vec3Fx::new(Fx::from_int(1_000), Fx::ZERO, Fx::ZERO),
        ],
    };
    let rod_hit = cast_convex3(
        &unit,
        Vec3Fx::new(Fx::from_int(15), Fx::from_int(3), Fx::ZERO),
        QuatFx::IDENTITY,
        Vec3Fx::new(Fx::ZERO, Fx::from_int(-4), Fx::ZERO),
        &rod,
        Vec3Fx::ZERO,
        QuatFx::IDENTITY,
    )
    .expect("sphere dropping onto collinear 2 km hull rod must hit");
    assert!((rod_hit.fraction.raw() - Fx::ratio(1, 2).raw()).abs() <= 16);
    assert!(rod_hit.normal.y > Fx::ratio(99, 100));

    let huge = floor_of(15_000);
    let huge_hit = cast_convex3(
        &Convex3::CapsuleY {
            half_height: Fx::ONE,
            radius: Fx::ONE,
        },
        Vec3Fx::new(
            Fx::from_int(-14_000),
            Fx::from_int(16_005),
            Fx::from_int(14_000),
        ),
        QuatFx::IDENTITY,
        Vec3Fx::new(Fx::ZERO, Fx::from_int(-10), Fx::ZERO),
        &huge,
        Vec3Fx::new(Fx::ZERO, Fx::from_int(16_000), Fx::ZERO),
        QuatFx::IDENTITY,
    )
    .expect("cast onto 30 km slab at 16 km elevation must hit without overflow");
    assert!((huge_hit.fraction.raw() - Fx::ratio(1, 5).raw()).abs() <= 16);
    assert_eq!(huge_hit.normal, Vec3Fx::Y);

    // A 30 km sliver triangle with a 1-LSB apex bulge exercises the shifted collinear interior fallback without dividing by zero.
    let sliver = Convex3::Hull {
        points: vec![
            Vec3Fx::new(Fx::from_int(-15_000), Fx::ZERO, Fx::ZERO),
            Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx(1)),
            Vec3Fx::new(Fx::from_int(15_000), Fx::ZERO, Fx::ZERO),
        ],
    };
    let sliver_hit = cast_convex3(
        &unit,
        Vec3Fx::new(Fx::ZERO, Fx::from_int(3), Fx(4)),
        QuatFx::IDENTITY,
        Vec3Fx::new(Fx::ZERO, Fx::from_int(-4), Fx(-8)),
        &sliver,
        Vec3Fx::ZERO,
        QuatFx::IDENTITY,
    )
    .expect("sphere crossing 30 km 1-LSB sliver triangle must hit without zero division");
    assert!((sliver_hit.fraction.raw() - Fx::ratio(1, 2).raw()).abs() <= 32);

    // Saturated extreme coordinates must terminate cleanly without arithmetic overflow.
    let hi = Fx(i32::MAX);
    let lo = Fx(i32::MIN);
    let _ = cast_convex3(
        &unit,
        Vec3Fx::new(hi, hi, hi),
        QuatFx::IDENTITY,
        Vec3Fx::new(lo, lo, lo),
        &huge,
        Vec3Fx::new(lo, lo, lo),
        QuatFx::IDENTITY,
    );
}
