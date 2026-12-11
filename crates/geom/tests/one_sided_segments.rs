//! Test 16 of the shapes and maps contract: one-sided segments with ghost vertices keep seams
//! smooth (fixed rule 5's corner rule), pass movers from behind, and tie at shared vertices.

use fixed::{Fx, Vec2Fx};
use geom::{Convex, Segment, Sidedness, front_normal, segment_cast, segment_contact};

const U: i32 = 65_536;

fn v(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx(x), Fx(y))
}

fn u(x: i32, y: i32) -> Vec2Fx {
    v(x * U, y * U)
}

/// The segments of an open chain through `points`, each with its neighbors' far points as ghosts.
fn chain(points: &[Vec2Fx], sided: Sidedness) -> Vec<Segment> {
    (0..points.len() - 1)
        .map(|i| Segment {
            a: points[i],
            b: points[i + 1],
            ghost: if sided == Sidedness::One {
                [
                    i.checked_sub(1).map(|j| points[j]),
                    points.get(i + 2).copied(),
                ]
            } else {
                [None, None]
            },
            sided,
        })
        .collect()
}

/// A straight floor of `n` one-unit segments from `x = n` down to `x = 0`, so its front faces up.
fn floor(n: i32, sided: Sidedness) -> Vec<Segment> {
    let points: Vec<_> = (0..=n).rev().map(|x| u(x, 0)).collect();
    chain(&points, sided)
}

fn movers(at: Vec2Fx) -> [Convex; 2] {
    [
        Convex::aabb(v(3 * U / 4, U / 2)).translate(at.add(v(0, U / 2))),
        Convex::from_parts(vec![v(-U / 2, 0), v(U / 2, 0)], Fx(U / 4))
            .expect("capsule")
            .translate(at.add(v(0, U / 4))),
    ]
}

fn in_cone(first: Vec2Fx, second: Vec2Fx, n: Vec2Fx) -> bool {
    let cross = |a: Vec2Fx, b: Vec2Fx| {
        i64::from(a.x.raw()) * i64::from(b.y.raw()) - i64::from(a.y.raw()) * i64::from(b.x.raw())
    };
    cross(first, n) >= 0 && cross(n, second) >= 0
}

#[test]
fn one_sided_ghosts_keep_seams_smooth() {
    let up = u(0, 1);

    // A box and a capsule across 2 to 64 collinear segments see only the face normal: resting,
    // sunk slightly, sliding down onto the floor and landing on it.
    let mut reports = 0;
    let mut snags = 0;
    for n in [2, 3, 8, 64] {
        let one = floor(n, Sidedness::One);
        let two = floor(n, Sidedness::Two);
        let mut x = U + 3;
        while x < (n - 1) * U {
            for sink in [0, U / 16] {
                for (mover, twin) in movers(v(x, -sink)).iter().zip(movers(v(x, -sink))) {
                    for (segment, plain) in one.iter().zip(&two) {
                        if let Some(contact) = segment_contact(mover, segment) {
                            assert_eq!(contact.normal, up, "n {n} x {x} sink {sink}");
                            reports += 1;
                        }
                        if segment_contact(&twin, plain).is_some_and(|c| c.normal != up) {
                            snags += 1;
                        }
                        for delta in [v(-U / 2, -U / 64), v(U / 3, -U / 64)] {
                            if let Some(hit) = segment_cast(mover, segment, delta) {
                                assert_eq!(hit.normal.unwrap_or(up), up);
                            }
                        }
                        let fall = mover.translate(u(0, 1));
                        if let Some(hit) = segment_cast(&fall, segment, v(U / 5, -2 * U)) {
                            assert_eq!(hit.normal, Some(up), "n {n} x {x} sink {sink}");
                            reports += 1;
                        }
                    }
                }
            }
            x += U / 7;
        }
    }
    assert!(reports > 1_000, "{reports} reports");
    // The same seams without ghosts and sidedness do snag, so the sweep above exercises them.
    assert!(snags > 0, "the two-sided floor never snagged");

    // Same-time ties: a box landing on a seam meets both segments at the same time, face up.
    let seam = floor(2, Sidedness::One);
    let falling = Convex::aabb(u(1, 1)).translate(u(1, 3));
    let first = segment_cast(&falling, &seam[0], u(0, -4));
    assert_eq!(
        first.map(|h| (h.toi, h.normal)),
        Some((Fx(U / 2), Some(up)))
    );
    assert_eq!(segment_cast(&falling, &seam[1], u(0, -4)), first);

    // Behind-side passage: a mover whose core centre is behind the line gets nothing, even when
    // it overlaps; a cast from behind passes; a cast moving away or along the face is a miss.
    let below = Convex::aabb(u(1, 1)).translate(v(U, -U + U / 4));
    for segment in &seam {
        assert_eq!(segment_contact(&below, segment), None);
        assert_eq!(
            segment_cast(
                &Convex::circle(Fx(U / 2)).translate(u(1, -2)),
                segment,
                u(0, 4)
            ),
            None
        );
        let resting = Convex::aabb(u(1, 1)).translate(u(1, 1));
        assert_eq!(segment_cast(&resting, segment, u(0, 1)), None);
        assert_eq!(segment_cast(&resting, segment, u(1, 0)), None);
        assert_eq!(
            segment_cast(&resting, segment, v(U, -1)).map(|h| h.normal),
            Some(Some(up))
        );
    }
    // A two-sided floor stops the same casts.
    let plain = floor(2, Sidedness::Two);
    assert!(segment_contact(&below, &plain[0]).is_some());

    // A convex corner (a hilltop): every normal is a face normal or inside the closed cone of the
    // two face normals, and something reports wherever the two-sided segments touch.
    let hill = chain(&[u(8, 0), u(4, 0), u(0, -1)], Sidedness::One);
    let (left, right) = (
        front_normal(u(8, 0), u(4, 0)),
        front_normal(u(4, 0), u(0, -1)),
    );
    let mut rejected = 0;
    for dx in -6..=6 {
        for dy in 1..=6 {
            let centre = u(4, 0).add(v(dx * U / 6, dy * U / 5));
            let ball = Convex::circle(Fx(6 * U / 5)).translate(centre);
            let (mut any, mut touched) = (false, false);
            for segment in &hill {
                let plain = Segment {
                    sided: Sidedness::Two,
                    ghost: [None, None],
                    ..*segment
                };
                touched |= segment_contact(&ball, &plain).is_some();
                match segment_contact(&ball, segment) {
                    Some(contact) => {
                        let n = contact.normal;
                        assert!(
                            n == left || n == right || in_cone(left, right, n),
                            "normal {n:?} outside the cone at {centre:?}"
                        );
                        any = true;
                    }
                    None => rejected += usize::from(segment_contact(&ball, &plain).is_some()),
                }
            }
            assert_eq!(any, touched, "a contact went missing at {centre:?}");
        }
    }
    assert!(
        rejected > 0,
        "the cone never handed a contact to the neighbor"
    );
    // The case above in detail: near the top, over the downslope, the flat top owns nothing.
    let over = Convex::circle(Fx(6 * U / 5)).translate(v(7 * U / 2, U));
    assert_eq!(segment_contact(&over, &hill[0]), None);
    assert_eq!(
        segment_contact(&over, &hill[1]).map(|c| c.normal),
        Some(right)
    );

    // A concave corner (a floor meeting a rising wall): past the end of the floor, the floor still
    // reports its face normal with the depth measured along it; the wall reports its own face.
    let valley = chain(&[u(8, 0), u(4, 0), u(0, 4)], Sidedness::One);
    let ball = Convex::circle(Fx(U)).translate(v(15 * U / 4, 26_214));
    let on_floor = segment_contact(&ball, &valley[0]).expect("floor");
    assert_eq!((on_floor.normal, on_floor.depth), (up, Fx(39_322)));
    let on_wall = segment_contact(&ball, &valley[1]).expect("wall");
    assert_eq!(on_wall.normal, front_normal(u(4, 0), u(0, 4)));
    // Without the ghost the floor's end is round and its normal tilts toward the wall.
    let bare = Segment {
        ghost: [None, None],
        ..valley[0]
    };
    let round = segment_contact(&ball, &bare).expect("bare floor");
    assert!(round.normal.x < Fx::ZERO && round.normal.y > Fx::ZERO);

    // The one-sided rules keep exact translation invariance.
    for shift in [v(1, -1), v(-123_457, 98_765), u(-300, 200)] {
        let moved = |s: &Segment| Segment {
            a: s.a.add(shift),
            b: s.b.add(shift),
            ghost: s.ghost.map(|g| g.map(|g| g.add(shift))),
            sided: s.sided,
        };
        for segment in hill.iter().chain(&valley).chain(&seam) {
            for mover in [&over, &ball, &falling, &below] {
                let base = segment_contact(mover, segment);
                let other = segment_contact(&mover.translate(shift), &moved(segment));
                assert_eq!(
                    other.map(|c| (c.point.sub(shift), c.normal, c.depth)),
                    base.map(|c| (c.point, c.normal, c.depth))
                );
                for delta in [u(0, -4), v(U / 3, -U), v(-U, -U / 7)] {
                    assert_eq!(
                        segment_cast(&mover.translate(shift), &moved(segment), delta),
                        segment_cast(mover, segment, delta)
                    );
                }
            }
        }
    }
}
