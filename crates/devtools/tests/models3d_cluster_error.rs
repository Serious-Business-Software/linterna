//! The simpler versions of a mesh say truly how far they are from the full one, in place and in how they look.

mod support {
    pub mod ball;
    pub mod built;
}

use support::ball::ball;
use support::built::{Built, built};

/// How far a point is from a triangle, by looking at many points of it.
fn far_from(p: [f32; 3], t: [[f32; 3]; 3]) -> f32 {
    let mut best = f32::MAX;
    for i in 0..=8 {
        for j in 0..=8 - i {
            let s = [i, j, 8 - i - j].map(|v| v as f32 / 8.0);
            let d = [0, 1, 2].map(|k| (0..3).map(|c| t[c][k] * s[c]).sum::<f32>() - p[k]);
            best = best.min(d.iter().map(|v| v * v).sum());
        }
    }
    best.sqrt()
}

#[test]
fn no_place_is_further_off_than_the_error_says() {
    let b = built(ball(20, 0.12), |_| [1.0; 8]);
    let last = f32::from_bits(b.part.groups.last().unwrap().error);
    let mut fewest = usize::MAX;
    for share in [0.02, 0.1, 0.3, 1.0] {
        let allowed = last * share;
        let tris = b.drawn(&b.beyond(allowed));
        assert_eq!(b.closed(&tris).1, 0);
        fewest = fewest.min(tris.len());
        let tris: Vec<_> = tris
            .iter()
            .map(|t| t.map(|v| b.mesh.0[v as usize]))
            .collect();
        for p in b.mesh.0.iter().step_by(13) {
            let off = tris
                .iter()
                .map(|&t| far_from(*p, t))
                .fold(f32::MAX, f32::min);
            // The points looked at are up to an eighth of a triangle's side apart, and the coarsest side is 0.6.
            assert!(off <= allowed + 0.045, "{off} off at an error of {allowed}");
        }
    }
    assert!(fewest <= 400, "{fewest} triangles at the coarsest");
}

#[test]
fn a_smoother_mesh_needs_fewer_triangles_for_the_same_error() {
    let count = |bumps| {
        let b = built(ball(24, bumps), |_| [1.0; 8]);
        b.drawn(&b.beyond(0.03)).len()
    };
    let [smooth, rough] = [count(0.0), count(0.15)];
    assert!(smooth * 3 < rough * 2, "{smooth} and {rough}");
    assert!(rough <= 24 * 24 * 12 / 2, "{rough}");
}

#[test]
fn paint_is_kept_until_it_is_too_small_to_see() {
    let painted = |p: [f32; 3]| {
        let dark = (p[0] * 4.0).floor() as i32 + (p[1] * 4.0).floor() as i32;
        let c = if dark & 1 == 0 { 1.0 } else { 0.1 };
        [c, c, c, 1.0, 0.0, 0.0, 0.0, 0.0]
    };
    let b = built(ball(24, 0.0), painted);
    let plain = built(ball(24, 0.0), |_| [1.0; 8]);
    let count = |b: &Built, error| b.drawn(&b.beyond(error)).len();
    assert!(count(&b, 0.05) > count(&plain, 0.05) * 2);
    // Far away it is as simple as any other.
    assert!(count(&b, 10.0) <= 400, "{}", count(&b, 10.0));
}
