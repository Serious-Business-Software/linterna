//! A part that bones and morphs move is left out only when no camera sees where they put it.

mod support {
    pub mod posed;
}

use fixed::{Fx, Vec3Fx};
use game::d3::AlphaMode3d;
use render::capture::Capturer;
use support::posed::{Shot, band, both, moved, tenths};

#[test]
fn a_posed_part_is_drawn_wherever_it_shows() {
    let mut cap = Capturer::new().unwrap();
    let mesh = band();
    let still = moved(Vec3Fx::ZERO, 0);
    let (mut left_out, mut shown) = (0, 0);
    let poses = [
        vec![still, still],
        vec![still, moved(tenths(30, 25, -10), 70)],
        vec![
            moved(tenths(-40, 10, 0), 200),
            moved(tenths(0, -40, 5), -30),
        ],
        // A pose without the second bone, which then stays where it is.
        vec![moved(tenths(-60, 0, 0), 0)],
    ];
    for (p, bones) in poses.iter().enumerate() {
        for lift in [Fx::ZERO, Fx::ONE, Fx::ratio(-5, 4)] {
            for at in (0..63).map(|i| [i % 9 * 20 - 80, i / 9 * 20 - 60]) {
                let alpha_mode =
                    [AlphaMode3d::Opaque, AlphaMode3d::Blend][usize::from(at[1] % 40 == 0)];
                let shot = Shot {
                    mesh,
                    bones,
                    lift,
                    alpha_mode,
                    at,
                };
                let [(skipped, less), (whole, more)] = both(&mut cap, &shot);
                assert!(skipped == whole, "pose {p}, lift {lift:?}, at {at:?}");
                assert_eq!(more.draws, 1);
                match less.draws {
                    0 => left_out += 1,
                    _ => shown += 1,
                }
            }
        }
    }
    assert!(
        left_out > 200 && shown > 100,
        "{left_out} left out, {shown} shown"
    );
}

#[test]
fn only_the_pose_counts_and_not_where_the_part_was_made() {
    let mut cap = Capturer::new().unwrap();
    let mesh = band();
    let away = [moved(tenths(200, 0, 0), 0); 2];
    let mut draws = |at| {
        let shot = Shot {
            mesh,
            bones: &away,
            lift: Fx::ZERO,
            alpha_mode: AlphaMode3d::Opaque,
            at,
        };
        both(&mut cap, &shot)[0].1.draws
    };
    assert_eq!(draws([200, 0]), 1);
    // The squares without bones are still where they were made, so the part reaches back to them.
    assert_eq!(draws([14, 0]), 1);
    assert_eq!(draws([-40, 0]), 0);
}
