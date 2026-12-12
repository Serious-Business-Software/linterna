//! Test 15 of the shapes and maps contract: two-sided segment contact and cast kernels follow the
//! cast rules of physics (endpoint hits, grazing, initial overlap, zero motion, round ends, ties)
//! and are exactly translation-invariant.

use fixed::{Fx, Vec2Fx};
use geom::{CastHit, Convex, Segment, Sidedness, segment_cast, segment_contact};

const U: i32 = 65_536;

fn v(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx(x), Fx(y))
}

fn u(x: i32, y: i32) -> Vec2Fx {
    v(x * U, y * U)
}

fn two(a: Vec2Fx, b: Vec2Fx) -> Segment {
    Segment {
        a,
        b,
        ghost: [None, None],
        sided: Sidedness::Two,
    }
}

fn circle(radius: i32, at: Vec2Fx) -> Convex {
    Convex::circle(Fx(radius)).translate(at)
}

fn unit_box(at: Vec2Fx) -> Convex {
    Convex::aabb(u(1, 1)).translate(at)
}

fn hit(toi: i32, normal: Option<Vec2Fx>) -> Option<CastHit> {
    Some(CastHit {
        toi: Fx(toi),
        normal,
    })
}

#[test]
fn segment_kernels_follow_cast_rules() {
    let floor = two(u(-5, 0), u(5, 0));

    // A circle falling onto the face stops halfway, with the face normal.
    let ball = circle(U, u(0, 3));
    assert_eq!(
        segment_cast(&ball, &floor, u(0, -4)),
        hit(U / 2, Some(u(0, 1)))
    );
    // Two-sided: the same from below, with the normal facing down.
    let under = circle(U, u(0, -3));
    assert_eq!(
        segment_cast(&under, &floor, u(0, 4)),
        hit(U / 2, Some(u(0, -1)))
    );
    // A miss, and a segment too far away for the swept bounds.
    assert_eq!(segment_cast(&ball, &floor, u(0, -1)), None);
    assert_eq!(
        segment_cast(&ball, &two(u(40, 0), u(50, 0)), u(0, -4)),
        None
    );

    // A hit exactly at the end of the displacement counts.
    let side = circle(U, u(7, 0));
    assert_eq!(segment_cast(&side, &floor, u(-1, 0)), hit(U, Some(u(1, 0))));
    assert_eq!(segment_cast(&side, &floor, v(-U + 1, 0)), None);

    // Round ends: near an endpoint the normal points from it toward the mover.
    let corner = circle(5 * U, u(8, 4));
    let touch = segment_contact(&corner, &floor).expect("touching the end");
    assert_eq!(touch.normal, v(39_321, 52_428));
    assert_eq!(touch.depth, Fx::ZERO);
    let deeper = segment_contact(&circle(6 * U, u(8, 4)), &floor).expect("overlapping the end");
    assert_eq!(deeper.normal, v(39_321, 52_428));
    assert_eq!(deeper.depth, Fx(U));
    assert_eq!(segment_contact(&circle(5 * U - 1, u(8, 4)), &floor), None);

    // Grazing: a box resting on the face and sliding along it hits at time zero with the face
    // normal; moving away is a miss.
    let resting = unit_box(u(0, 1));
    let contact = segment_contact(&resting, &floor).expect("resting");
    assert_eq!((contact.normal, contact.depth), (u(0, 1), Fx::ZERO));
    assert_eq!(
        segment_cast(&resting, &floor, u(3, 0)),
        hit(0, Some(u(0, 1)))
    );
    assert_eq!(segment_cast(&resting, &floor, u(0, 1)), None);

    // Initial overlap reports time zero with no normal.
    let sunk = unit_box(v(0, U / 2));
    assert_eq!(segment_cast(&sunk, &floor, u(2, 0)), hit(0, None));
    let sunk_contact = segment_contact(&sunk, &floor).expect("overlapping");
    assert_eq!(
        (sunk_contact.normal, sunk_contact.depth),
        (u(0, 1), Fx(U / 2))
    );

    // Zero motion is an overlap test.
    assert_eq!(
        segment_cast(&resting, &floor, Vec2Fx::ZERO),
        hit(0, Some(u(0, 1)))
    );
    assert_eq!(segment_cast(&sunk, &floor, Vec2Fx::ZERO), hit(0, None));
    assert_eq!(segment_cast(&ball, &floor, Vec2Fx::ZERO), None);

    // Ties: two segments sharing a vertex report the same time and normal when the mover lands
    // exactly on it.
    let post = two(u(5, 0), u(5, -5));
    let onto = circle(U, u(5, 3));
    let first = segment_cast(&onto, &floor, u(0, -4));
    assert_eq!(first, hit(U / 2, Some(u(0, 1))));
    assert_eq!(segment_cast(&onto, &post, u(0, -4)), first);

    // Exact translation invariance: shifting everything by any integer vector changes no time,
    // depth or normal and moves contact points by exactly that vector.
    let movers = [
        circle(U, u(0, 3)),
        circle(5 * U, u(8, 4)),
        unit_box(v(12_345, 3 * U - 7)),
        unit_box(v(-U / 3, U / 2 + 1)),
        Convex::from_parts(
            vec![v(-70_001, -3), v(50_003, -40_000), v(9, 81_111)],
            Fx(777),
        )
        .expect("triangle")
        .translate(v(3, 2 * U + 1)),
    ];
    let segments = [
        floor,
        two(v(-3 * U + 1, -U - 3), v(4 * U - 5, U + 7)),
        two(u(2, -4), u(2, 4)),
        post,
    ];
    let deltas = [
        u(0, -4),
        v(3 * U + 11, -5 * U + 3),
        v(-7, -2 * U - 1),
        Vec2Fx::ZERO,
    ];
    let shifts = [
        v(1, -1),
        v(-1, 1),
        v(-123_457, 98_765),
        u(200, -300),
        v(-3 * U - 1, 7),
    ];
    let mut hits = 0;
    for mover in &movers {
        for segment in &segments {
            let base_contact = segment_contact(mover, segment);
            let base_casts: Vec<_> = deltas
                .iter()
                .map(|&delta| segment_cast(mover, segment, delta))
                .collect();
            hits += usize::from(base_contact.is_some());
            hits += base_casts.iter().filter(|cast| cast.is_some()).count();
            for &t in &shifts {
                let moved = mover.translate(t);
                let shifted = Segment {
                    a: segment.a.add(t),
                    b: segment.b.add(t),
                    ..*segment
                };
                let contact = segment_contact(&moved, &shifted);
                assert_eq!(
                    contact.map(|c| (c.point.sub(t), c.normal, c.depth)),
                    base_contact.map(|c| (c.point, c.normal, c.depth))
                );
                for (delta, base) in deltas.iter().zip(&base_casts) {
                    assert_eq!(segment_cast(&moved, &shifted, *delta), *base);
                }
            }
        }
    }
    assert!(
        hits >= 20,
        "the invariance sweep must exercise hits, got {hits}"
    );
}
