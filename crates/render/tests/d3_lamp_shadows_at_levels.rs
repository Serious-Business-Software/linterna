//! Shadows of lamps are right at every level of detail, also where their maps are smaller.

mod support {
    pub mod every_kind;
    pub mod lamp_pictures;
    pub mod lamps;
}

use fixed::{Fx, Vec2Fx};
use game::Color;
use game::d3::{BillboardMode, DrawItem3d, DrawList3d};
use game::render::Detail;
use render::capture::Capturer;
use support::every_kind::Things;
use support::lamp_pictures::{Eye, apart, strong};
use support::lamps::{at, block, camera, draw, point, scene, shadowed, spot};

fn at_level(detail: Detail) -> Capturer {
    let mut cap = Capturer::new().unwrap();
    cap.composer().set_detail(detail);
    cap
}

/// A white sprite of 1 by 2 units around the middle that casts.
fn board(how: BillboardMode) -> DrawItem3d {
    let mut made = DrawList3d::new();
    Things::new().push(&mut made, 10);
    let mut item = made.items()[0].2.clone();
    if let DrawItem3d::Billboard {
        pos,
        size,
        mode,
        tint,
        cast_shadows,
        ..
    } = &mut item
    {
        *pos = at([0, 0, 0]);
        *size = Vec2Fx::new(Fx::ONE, Fx::from_int(2));
        (*mode, *tint, *cast_shadows) = (how, Color::White, true);
    }
    item
}

#[test]
fn a_wall_keeps_light_off_the_floor_behind_it() {
    let eye = Eye([0, 90, 50], [0, 0, 0]);
    let floor = block([0, -1, 0], [200, 2, 200]);
    let wall = block([0, 10, 0], [2, 20, 60]);
    let (behind, before) = ([12, 0, 0], [-12, 0, 0]);
    for detail in Detail::ALL {
        let mut cap = at_level(detail);
        for lamp in [
            point([-30, 20, 0], 120),
            spot([-30, 20, 0], [0, 0, 0], 120, 50),
        ] {
            let mut shot = |strength: i32, wall: Option<&DrawItem3d>| {
                let mut items = vec![strong(&lamp, strength), floor.clone()];
                items.extend(wall.cloned());
                let list = shadowed(&scene(camera(eye.0, eye.1), &items), 8);
                let pixels = draw(&mut cap, &list).pixels;
                [behind, before].map(|place| eye.green(&pixels, place))
            };
            let (dark, lit, shade) = (shot(0, None), shot(60, None), shot(60, Some(&wall)));
            assert!(lit[0] > dark[0] + 40, "{detail:?}: {dark:?} {lit:?}");
            assert!((shade[0] - dark[0]).abs() <= 1, "{detail:?}: {shade:?}");
            assert!(
                (shade[1] - lit[1]).abs() <= 1,
                "{detail:?}: {shade:?} {lit:?}"
            );
        }
    }
}

#[test]
fn a_closed_room_does_not_darken_itself() {
    let mut items = vec![];
    for side in [-1, 1] {
        items.push(block([41 * side, 0, 0], [2, 60, 80]));
        items.push(block([0, 31 * side, 0], [80, 2, 80]));
        items.push(block([0, 0, 41 * side], [80, 60, 2]));
    }
    for detail in Detail::ALL {
        let mut cap = at_level(detail);
        for lamp in [[0, 0, 0], [30, 20, -30], [-36, -10, 5], [10, 27, -20]] {
            let mut all = items.clone();
            all.push(strong(&point(lamp, 150), 30));
            for to in [[-10, -12, -40], [39, 5, -20]] {
                let list = scene(camera([0, 5, 30], to), &all);
                let [off, on] = [0, 8].map(|most| draw(&mut cap, &shadowed(&list, most)));
                assert_eq!(on.lamps.lamps, 1);
                let worst = apart(&off.pixels, &on.pixels);
                assert!(worst <= 2, "{detail:?}, lamp at {lamp:?}: {worst}");
            }
        }
    }
}

#[test]
fn a_sprite_is_out_of_its_own_shadow_and_under_its_roof() {
    let eye = Eye([0, 0, 60], [0, 0, 0]);
    for detail in Detail::ALL {
        let mut cap = at_level(detail);
        for how in [BillboardMode::Spherical, BillboardMode::CylindricalY] {
            let sprite = board(how);
            for place in [[0, 50, 5], [10, 50, 10], [10, 30, 30], [-25, 5, 8]] {
                let (lamp, above) = (point(place, 200), place[1] > 20);
                let mut shot = |strength: i32, roof: bool, most: u8| {
                    let mut items = vec![strong(&lamp, strength), sprite.clone()];
                    items.extend(roof.then(|| block([0, 20, 0], [60, 2, 60])));
                    let list = shadowed(&scene(camera(eye.0, eye.1), &items), most);
                    draw(&mut cap, &list).pixels
                };
                let (off, on) = (shot(100, false, 0), shot(100, false, 8));
                let worst = apart(&off, &on);
                assert!(worst <= 2, "{detail:?}, {how:?}, {place:?}: {worst}");
                let under = eye.green(&shot(100, true, 8), [0, 0, 0]);
                let dark = eye.green(&shot(0, true, 8), [0, 0, 0]);
                let lit = eye.green(&on, [0, 0, 0]);
                assert!(lit > dark + 20, "{detail:?}, {how:?}: {dark} {lit}");
                let wanted = if above { dark } else { lit };
                assert!(
                    (under - wanted).abs() <= 1,
                    "{detail:?}, {how:?}, {place:?}: {under}"
                );
            }
        }
    }
}
