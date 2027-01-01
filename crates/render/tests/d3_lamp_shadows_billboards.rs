//! Flat sprites cast shadows of lamps as if they faced each of them, and do not stand in their own.

mod support {
    pub mod every_kind;
    pub mod lamp_pictures;
    pub mod lamps;
}

use fixed::{Fx, QuatFx, Vec2Fx};
use game::d3::{AlphaMode3d, BillboardMode, DrawItem3d, DrawList3d};
use game::{Color, Rgba};
use render::capture::Capturer;
use support::every_kind::Things;
use support::lamp_pictures::{Eye, apart, strong};
use support::lamps::{at, block, camera, draw, point, scene, shadowed, spot};

const MODES: [BillboardMode; 3] = [
    BillboardMode::Spherical,
    BillboardMode::CylindricalY,
    BillboardMode::Fixed(QuatFx::IDENTITY),
];

/// A white sprite with its middle at a place, `wide` by `high` tenths of a unit.
fn board(place: [i32; 3], [wide, high]: [i32; 2], how: BillboardMode, casts: bool) -> DrawItem3d {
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
        *pos = at(place);
        *size = Vec2Fx::new(Fx::ratio(wide, 10), Fx::ratio(high, 10));
        (*mode, *tint, *cast_shadows) = (how, Color::White, casts);
    }
    item
}

fn greens(cap: &mut Capturer, eye: Eye, items: &[DrawItem3d], places: &[[i32; 3]]) -> Vec<i32> {
    let list = shadowed(&scene(camera(eye.0, eye.1), items), 8);
    let pixels = draw(cap, &list).pixels;
    places.iter().map(|&p| eye.green(&pixels, p)).collect()
}

#[test]
fn every_kind_of_sprite_casts_as_wide_as_it_is() {
    let mut cap = Capturer::new().unwrap();
    // The lamp shines at a wall with the sprite halfway, and the camera looks from the side.
    let eye = Eye([50, 20, 40], [0, 20, -30]);
    let wall = block([0, 20, -31], [200, 200, 2]);
    let (behind, beside) = (
        [[0, 20, -30], [11, 20, -30], [-11, 20, -30]],
        [[-16, 20, -30]; 1],
    );
    let places: Vec<[i32; 3]> = behind.iter().chain(&beside).copied().collect();
    for lamp in [
        point([0, 20, 60], 150),
        spot([0, 20, 60], [0, 20, 0], 150, 40),
    ] {
        let lamp = strong(&lamp, 90);
        let mut shot = |between: Option<DrawItem3d>, lamp: DrawItem3d| {
            let mut items = vec![wall.clone(), lamp];
            items.extend(between);
            greens(&mut cap, eye, &items, &places)
        };
        let (dark, lit) = (shot(None, strong(&lamp, 0)), shot(None, lamp.clone()));
        assert!((0..4).all(|k| lit[k] > dark[k] + 60), "{dark:?} {lit:?}");
        for how in MODES {
            let sprite = |casts| Some(board([0, 20, 0], [16, 16], how, casts));
            let found = shot(sprite(true), lamp.clone());
            assert!(
                (0..3).all(|k| (found[k] - dark[k]).abs() <= 1),
                "{how:?}: {found:?}, not {dark:?}"
            );
            assert!((found[3] - lit[3]).abs() <= 1, "{how:?}: {found:?} {lit:?}");
            assert_eq!(
                shot(sprite(false), lamp.clone()),
                lit,
                "{how:?} may not cast"
            );
            // What the cut leaves out casts nothing.
            let mut faint = sprite(true).unwrap();
            if let DrawItem3d::Billboard {
                tint, alpha_mode, ..
            } = &mut faint
            {
                *tint = Color::Rgba(Rgba::new(255, 255, 255, 90));
                *alpha_mode = AlphaMode3d::Mask { cutoff: 128 };
            }
            assert_eq!(shot(Some(faint), lamp.clone()), lit, "{how:?} is cut out");
        }
    }
}

#[test]
fn each_lamp_sees_the_front_of_a_sprite() {
    let mut cap = Capturer::new().unwrap();
    let eye = Eye([0, 90, 60], [0, 0, 0]);
    // Lamps to the side and in front, so that one way to turn it could not do for both.
    let lamps = [point([-60, 30, 0], 130), point([0, 30, -60], 130)];
    let floor = block([0, -1, 0], [300, 2, 300]);
    let (one, two) = ([30, 0, 6], [6, 0, 28]);
    for how in &MODES[..2] {
        let sprite = board([0, 10, 0], [16, 20], *how, true);
        let mut shot = |on: [i32; 2], between: bool| {
            let mut items = vec![floor.clone()];
            items.extend([0, 1].map(|k| strong(&lamps[k], on[k] * 60)));
            items.extend(between.then(|| sprite.clone()));
            greens(&mut cap, eye, &items, &[one, two])
        };
        let (first, second) = (shot([1, 0], false), shot([0, 1], false));
        let both = shot([1, 1], true);
        // Each place has only the light of the other lamp.
        assert!(
            (both[0] - second[0]).abs() <= 1,
            "{how:?}: {both:?} {second:?}"
        );
        assert!(
            (both[1] - first[1]).abs() <= 1,
            "{how:?}: {both:?} {first:?}"
        );
        assert!(shot([1, 1], false)[0] > both[0] + 9);
    }
}

#[test]
fn a_sprite_does_not_stand_in_its_own_shadow() {
    let mut cap = Capturer::new().unwrap();
    for how in &MODES {
        let sprite = board([0, 0, 0], [10, 30], *how, true);
        for lamp in [
            [0, 40, 1],
            [10, 30, 10],
            [-25, 5, 8],
            [3, -18, 12],
            [30, 40, 90],
        ] {
            for eye in [[0, 0, 45], [20, 10, 40], [-30, 25, 25]] {
                let lamp = strong(&point(lamp, 200), 40);
                let list = scene(camera(eye, [0, 0, 0]), &[lamp, sprite.clone()]);
                let [off, on] = [0, 8].map(|most| draw(&mut cap, &shadowed(&list, most)));
                assert_eq!(on.lamps.lamps, 1);
                let worst = apart(&off.pixels, &on.pixels);
                assert!(worst <= 2, "{how:?} from {eye:?}: {worst}");
            }
        }
    }
}

#[test]
fn a_sprite_that_casts_still_takes_the_shadows_of_others() {
    let mut cap = Capturer::new().unwrap();
    let eye = Eye([0, 0, 60], [0, 0, 0]);
    for how in MODES {
        let sprite = board([0, 0, 0], [16, 16], how, true);
        let mut shot = |strength: i32, screen: bool| {
            let mut items = vec![strong(&point([0, 60, 60], 200), strength), sprite.clone()];
            items.extend(screen.then(|| block([0, 40, 40], [60, 2, 60])));
            greens(&mut cap, eye, &items, &[[0, 0, 0], [5, 5, 0], [-5, -5, 0]])
        };
        let (dark, lit, shade) = (shot(0, true), shot(90, false), shot(90, true));
        for k in 0..3 {
            assert!(lit[k] > dark[k] + 60, "{how:?}: {dark:?} {lit:?}");
            assert!(
                (shade[k] - dark[k]).abs() <= 1,
                "{how:?}: {dark:?} {shade:?}"
            );
        }
    }
}
