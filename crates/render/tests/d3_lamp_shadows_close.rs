//! What is out of its own shadow still takes those of things close to it.

mod support {
    pub mod every_kind;
    pub mod lamp_pictures;
    pub mod lamps;
    pub mod live_splats;
}

use assets3d::SplatExtras3d;
use fixed::{Fx, Vec2Fx};
use game::Color;
use game::d3::{BillboardMode, DrawItem3d, DrawList3d, SplatGloss3d, SplatLight3d};
use render::capture::Capturer;
use support::every_kind::Things;
use support::lamp_pictures::{Eye, apart, strong};
use support::lamps::{at, block, camera, draw, point, scene, shadowed};
use support::live_splats;

const TURNING: [BillboardMode; 2] = [BillboardMode::Spherical, BillboardMode::CylindricalY];

/// A white sprite around the middle that casts, in tenths of a unit.
fn board([wide, high]: [i32; 2], how: BillboardMode) -> DrawItem3d {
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
        *size = Vec2Fx::new(Fx::ratio(wide, 10), Fx::ratio(high, 10));
        (*mode, *tint, *cast_shadows) = (how, Color::White, true);
    }
    item
}

#[test]
fn a_roof_keeps_the_light_of_a_lamp_above_it_off_a_sprite() {
    let mut cap = Capturer::new().unwrap();
    let eye = Eye([0, 0, 60], [0, 0, 0]);
    let places = [[0, 0, 0], [0, 7, 0], [3, -7, 0]];
    for how in TURNING {
        let sprite = board([10, 20], how);
        for side in [3, 5, 10, 15, 25] {
            let lamp = point([0, 50, side], 200);
            let mut shot = |strength: i32, roof: bool| {
                let mut items = vec![strong(&lamp, strength), sprite.clone()];
                items.extend(roof.then(|| block([0, 20, 0], [60, 2, 60])));
                let list = shadowed(&scene(camera(eye.0, eye.1), &items), 8);
                let pixels = draw(&mut cap, &list).pixels;
                places.map(|place| eye.green(&pixels, place))
            };
            let (dark, lit, shade) = (shot(0, true), shot(200, false), shot(200, true));
            for k in 0..3 {
                assert!(lit[k] > dark[k] + 30, "{how:?} {side}: {dark:?} {lit:?}");
                let left = shade[k] - dark[k];
                assert!(left.abs() <= 1, "{how:?} {side}: {shade:?}, not {dark:?}");
            }
        }
    }
}

#[test]
fn a_sprite_under_a_steep_lamp_is_not_in_its_own_shadow() {
    let mut cap = Capturer::new().unwrap();
    for how in TURNING {
        for size in [[10, 20], [30, 10], [4, 40]] {
            let sprite = board(size, how);
            for lamp in [[0, 50, 1], [2, 50, 3], [-6, 30, 6], [1, -40, 4], [9, 24, 2]] {
                for eye in [[0, 0, 60], [35, 20, 45], [-40, -10, 40]] {
                    let lamp = strong(&point(lamp, 200), 100);
                    let list = scene(camera(eye, [0, 0, 0]), &[lamp, sprite.clone()]);
                    let [off, on] = [0, 8].map(|most| draw(&mut cap, &shadowed(&list, most)));
                    let worst = apart(&off.pixels, &on.pixels);
                    assert!(worst <= 2, "{how:?} of {size:?} from {eye:?}: {worst}");
                }
            }
        }
    }
}

#[test]
fn a_cloud_of_splats_takes_the_shadow_of_what_is_close_to_it() {
    let mut cap = Capturer::new().unwrap();
    let light = SplatLight3d {
        baked: Fx::ZERO,
        strength: Fx::ONE,
        gloss: SplatGloss3d::Packed,
    };
    let splats = live_splats::wall(24, 1.8, [180, 180, 180, 255]);
    let id = live_splats::pack(splats, &SplatExtras3d::default());
    let cloud = live_splats::live(id, at([0, 0, 0]), Some(light));
    let eye = Eye([40, 0, 40], [0, 0, 0]);
    let lamp = point([-40, 0, 40], 200);
    let mut shot = |strength: i32, screen: Option<i32>, most: u8| {
        let mut items = vec![strong(&lamp, strength), cloud.clone()];
        items.extend(screen.map(|near| block([-near, 0, near], [8, 14, 1])));
        let list = shadowed(&scene(camera(eye.0, eye.1), &items), most);
        draw(&mut cap, &list).pixels
    };
    let middle = |pixels: Vec<u8>| eye.green(&pixels, [0, 0, 0]);
    let (open, shadowless) = (shot(100, None, 8), shot(100, None, 0));
    assert_eq!(apart(&open, &shadowless), 0, "a cloud casts nothing");
    let (dark, lit) = (middle(shot(0, None, 8)), middle(open));
    assert!(lit > dark + 40, "{dark} {lit}");
    for near in [3, 5, 10] {
        let shade = middle(shot(100, Some(near), 8));
        assert!((shade - dark).abs() <= 2, "{near}: {shade}, not {dark}");
    }
}
