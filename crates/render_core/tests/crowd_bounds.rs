//! The box around a posed part holds what each of its bones moves, is not much larger than that, and is endless when a
//! bone has no place.

use render_core::frame3d::BoneMat3x4;
use render_core::view3d::{Box3, PosedBounds};

const BONES: u8 = 24;

/// Two corners for each bone, a little further along for each of them. Each bone moves its own two.
fn corners(joint: u8) -> [[f32; 3]; 2] {
    let x = f32::from(joint);
    [[x, -1.0, 0.25], [x + 0.5, 1.0, 2.0]]
}

fn part() -> PosedBounds {
    let vertices = (0..BONES)
        .flat_map(|j| corners(j).map(|corner| (corner, [j, 0, 0, 0], [1.0, 0.0, 0.0, 0.0])));
    PosedBounds::new(vertices)
}

/// Turns the axes round and moves each bone another way.
fn bone(joint: u8) -> BoneMat3x4 {
    let j = f32::from(joint);
    [
        [0.0, 1.0, 0.0, 40.0 - 3.0 * j],
        [0.0, 0.0, -1.0, (j - 9.0) * (j - 9.0)],
        [0.5, 0.0, 0.0, -100.0],
    ]
}

#[test]
fn a_box_is_as_large_as_what_the_bones_move() {
    let places = (0..BONES).flat_map(|j| {
        let m = bone(j);
        corners(j)
            .map(|p| [0, 1, 2].map(|r| m[r][0] * p[0] + m[r][1] * p[1] + m[r][2] * p[2] + m[r][3]))
    });
    let exact = Box3::around(places).unwrap();
    let found = part().posed(bone, [0.0; 3]);
    for k in 0..3 {
        for side in [-1.0, 1.0] {
            let end = |b: &Box3| side * (b.middle[k] + side * b.half[k]);
            let more = end(&found) - end(&exact);
            assert!((0.0..0.01).contains(&more), "{more} more along {k}");
        }
    }
}

#[test]
fn a_bone_without_a_place_makes_the_box_endless() {
    let part = part();
    let alone = PosedBounds::new([([1.0; 3], [0; 4], [1.0, 0.0, 0.0, 0.0])]);
    for odd in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        for (row, column) in [(0, 3), (1, 0), (2, 2)] {
            for wrong in [0, 11, BONES - 1] {
                let posed = |joint| {
                    let mut matrix = bone(joint);
                    if joint == wrong {
                        matrix[row][column] = odd;
                    }
                    matrix
                };
                assert_eq!(part.posed(posed, [0.0; 3]), Box3::EVERYWHERE);
                if wrong == 0 {
                    assert_eq!(alone.posed(posed, [0.0; 3]), Box3::EVERYWHERE);
                }
            }
        }
    }
}
