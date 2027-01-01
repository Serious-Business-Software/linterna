//! Something flat keeps light off from both sides when it is there from both.

mod support {
    pub mod every_kind;
    pub mod lamp_casters;
    pub mod lamp_pictures;
    pub mod lamps;
}

use fixed::Fx;
use game::d3::{DrawItem3d, DrawList3d, HeightFieldSpec};
use render::capture::Capturer;
use support::every_kind::Things;
use support::lamp_casters::{FLAT, push_flat};
use support::lamp_pictures::{Eye, strong};
use support::lamps::{at, block, camera, draw, grey, scene, shadowed, spot, sun};

const EYE: Eye = Eye([0, 90, 90], [0, 0, 0]);

/// The middle of a floor with a lamp above, and something between them.
fn middle(cap: &mut Capturer, light: &DrawItem3d, between: impl Fn(&mut DrawList3d)) -> i32 {
    let floor = block([0, -1, 0], [200, 2, 200]);
    let mut list = scene(camera(EYE.0, EYE.1), &[floor, light.clone()]);
    between(&mut list);
    EYE.green(&draw(cap, &shadowed(&list, 8)).pixels, [0, 0, 0])
}

#[test]
fn a_flat_thing_with_two_sides_casts_from_both() {
    let mut cap = Capturer::new().unwrap();
    let things = Things::new();
    let lamp = strong(&spot([0, 60, 0], [0, 0, 0], 120, 40), 40);
    let dark = middle(&mut cap, &strong(&lamp, 0), |_| {});
    let lit = middle(&mut cap, &lamp, |_| {});
    assert!(lit > dark + 60);
    for (which, name) in FLAT.iter().enumerate() {
        let mut shot = |up, both_sides| {
            middle(&mut cap, &lamp, |list| {
                push_flat(list, &things, (which, 9), ([0, 25, 0], up), both_sides);
            })
        };
        assert_eq!(shot(true, false), dark, "{name}, its side to the lamp");
        assert_eq!(shot(false, false), lit, "{name}, its back to the lamp");
        assert_eq!(shot(true, true), dark, "{name} with two sides");
        assert_eq!(shot(false, true), dark, "{name} with two, its back to it");
    }
}

#[test]
fn ground_with_two_sides_casts_up_from_a_lamp_below_it() {
    let mut cap = Capturer::new().unwrap();
    let eye = Eye([0, -60, 60], [0, 40, 0]);
    let lamp = strong(&spot([0, -40, 0], [0, 40, 0], 160, 40), 60);
    let mut shot = |lamp: &DrawItem3d, both_sides: bool| {
        let mut material = grey();
        material.double_sided = both_sides;
        let ground = DrawItem3d::HeightField {
            spec: HeightFieldSpec {
                // The ground is only made again when this changes.
                revision: 1 + u64::from(both_sides),
                origin: at([-10, 0, -10]),
                cols: 3,
                rows: 3,
                cell_size: Fx::ONE,
                heights: vec![Fx::ZERO; 9],
                material,
            },
            cast_shadows: true,
        };
        let ceiling = block([0, 41, 0], [200, 2, 200]);
        let list = scene(camera(eye.0, eye.1), &[ceiling, lamp.clone(), ground]);
        eye.green(&draw(&mut cap, &shadowed(&list, 8)).pixels, [0, 40, 0])
    };
    let dark = shot(&strong(&lamp, 0), true);
    let lit = shot(&lamp, false);
    assert!(lit > dark + 60, "{dark} {lit}");
    assert_eq!(shot(&lamp, true), dark);
}

#[test]
fn the_sun_still_goes_by_one_side() {
    let mut cap = Capturer::new().unwrap();
    let things = Things::new();
    let sun = sun([0, -10, 0], true);
    let mut shot = |up| {
        middle(&mut cap, &sun, |list| {
            push_flat(list, &things, (0, 9), ([0, 25, 0], up), true);
        })
    };
    assert!(shot(false) > shot(true) + 60);
}
