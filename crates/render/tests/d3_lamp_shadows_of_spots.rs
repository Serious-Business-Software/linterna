//! A spot light does not shine through a wall, on any kind of thing.

mod support {
    pub mod every_kind;
    pub mod lamp_pictures;
    pub mod lamps;
    pub mod packed_ball;
}

use fixed::{Angle, Fx, QuatFx, Vec3Fx};
use game::d3::{DrawItem3d, DrawList3d, Light3dKind, Lighting3d, Material3d, Primitive3d};
use game::{Color, Rgba};
use render::capture::Capturer;
use render::d3::LampShadowStats3d;
use support::every_kind::{KINDS, Things, place};
use support::lamp_pictures::{Eye, apart, strong};
use support::lamps::{at, block, camera, draw, grey, light, pose, scene, shadowed, spot, sun};
use support::packed_ball::{BALLS, item};

const EYE: Eye = Eye([0, 90, 90], [0, 0, 0]);

fn shapes(eye: Eye, items: &[DrawItem3d]) -> DrawList3d {
    scene(camera(eye.0, eye.1), items)
}

/// Green of each place without the lamps, with them, and with their shadows.
fn greens(
    cap: &mut Capturer,
    eye: Eye,
    items: &[DrawItem3d],
    places: &[[i32; 3]],
) -> Vec<[i32; 3]> {
    let [dark, lit] = [0, 40].map(|strength| {
        let items: Vec<DrawItem3d> = items.iter().map(|i| strong(i, strength)).collect();
        shapes(eye, &items)
    });
    let all = [dark, lit.clone(), shadowed(&lit, 8)].map(|list| draw(cap, &list).pixels);
    let of = |&p: &[i32; 3]| all.each_ref().map(|pixels| eye.green(pixels, p));
    places.iter().map(of).collect()
}

#[test]
fn a_scene_that_does_not_ask_looks_as_before() {
    let mut cap = Capturer::new().unwrap();
    for lighting in [
        None,
        Some(Lighting3d::LIGHTS_ONLY),
        Some(Lighting3d::default()),
    ] {
        let [on, off] = [true, false].map(|shadows| {
            let kind = Light3dKind::Spot {
                pos: at([0, 60, 0]),
                direction: Vec3Fx::new(Fx::ZERO, Fx::from_int(-1), Fx::ZERO),
                range: Fx::from_int(9),
                inner_cone: Angle::from_degrees(30),
                outer_cone: Angle::from_degrees(40),
            };
            let items = [
                light(kind, shadows),
                block([0, -1, 0], [200, 2, 200]),
                block([0, 20, 0], [20, 2, 20]),
            ];
            let mut list = DrawList3d::new();
            list.set_camera(camera(EYE.0, EYE.1));
            (1..).zip(items).for_each(|(id, item)| list.push(id, item));
            lighting.into_iter().for_each(|l| list.set_lighting(l));
            draw(&mut cap, &list)
        });
        assert!(on.pixels == off.pixels, "{lighting:?}");
        assert_eq!(on.lamps, LampShadowStats3d::default());
    }
}

#[test]
fn the_floor_behind_a_wall_is_dark_and_the_rest_is_lit() {
    let mut cap = Capturer::new().unwrap();
    // The roof covers the floor to x = 20 at twice its own size.
    let items = [
        spot([0, 60, 0], [0, 0, 0], 120, 50),
        block([0, -1, 0], [200, 2, 200]),
        block([0, 30, 0], [20, 2, 20]),
    ];
    let under = [[15, 0, 0], [-15, 0, 5], [-16, 0, 16], [16, 0, 14]];
    for [without, with, shadow] in greens(&mut cap, EYE, &items, &under) {
        assert!(with > without + 40, "{with} {without}");
        assert!((shadow - without).abs() <= 1, "{shadow} {without}");
    }
    let beside = [[27, 0, 0], [-27, 0, 0], [0, 0, 28], [-26, 0, 24]];
    for [without, with, shadow] in greens(&mut cap, EYE, &items, &beside) {
        assert!(with > without + 40);
        assert!((shadow - with).abs() <= 1, "{shadow} {with}");
    }
    let drawn = draw(&mut cap, &shadowed(&shapes(EYE, &items), 8));
    assert_eq!(drawn.lamps.texture_bytes, 3072 * 4096 * 4);
}

#[test]
fn a_caster_out_of_the_picture_casts_into_it() {
    let mut cap = Capturer::new().unwrap();
    let eye = Eye([0, 30, 30], [0, 0, 0]);
    let items = [
        spot([0, 120, 0], [0, 0, 0], 200, 30),
        block([0, -1, 0], [200, 2, 200]),
        block([0, 90, 0], [4, 2, 4]),
    ];
    let hidden = draw(&mut cap, &shadowed(&shapes(eye, &items), 8)).view;
    assert!(hidden.hidden == 1, "{hidden:?}");
    let found = greens(&mut cap, eye, &items, &[[0, 0, 0], [5, 0, 5], [14, 0, 0]]);
    for [without, with, shadow] in &found[..2] {
        assert!(
            with > &(without + 20) && (shadow - without).abs() <= 1,
            "{found:?}"
        );
    }
    let [_, with, shadow] = found[2];
    assert!((shadow - with).abs() <= 1, "{found:?}");
}

/// Every kind of thing before a white wall, with a lamp above that the camera does not see, and a screen that keeps
/// its light off.
#[test]
fn every_kind_of_thing_can_stand_in_the_shadow() {
    let mut cap = Capturer::new().unwrap();
    let things = Things::new();
    let list = |lamp: bool, screen: bool| {
        let mut list = scene(camera([0, 0, 120], [0, 0, 0]), &[]);
        let kind = Light3dKind::Spot {
            pos: at([0, 60, 110]),
            direction: Vec3Fx::new(Fx::ZERO, Fx::from_int(-6), Fx::from_int(-11)),
            range: Fx::from_int(40),
            inner_cone: Angle::from_degrees(34),
            outer_cone: Angle::from_degrees(35),
        };
        list.push(1, strong(&light(kind, true), if lamp { 300 } else { 0 }));
        if screen {
            list.push(2, block([0, 55, 100], [200, 20, 2]));
        }
        (0..KINDS.len()).for_each(|i| things.push(&mut list, i));
        list
    };
    let mut shot = |lamp, screen| draw(&mut cap, &shadowed(&list(lamp, screen), 8)).pixels;
    let [dark, lit, shade] = [(false, true), (true, false), (true, true)].map(|(l, s)| shot(l, s));
    let eye = Eye([0, 0, 120], [0, 0, 0]);
    for (i, name) in KINDS.iter().enumerate() {
        let [x, y] = place(i);
        // The ground with steps and the one with heights show their upper sides there.
        let front = [x, y, if i == 8 || i == 9 { 2 } else { 0 }];
        let [dark, lit, shade] = [&dark, &lit, &shade].map(|p| eye.green(p, front));
        // What glows by itself, clouds without light and lines take none.
        if i == 2 || i >= 13 {
            assert_eq!([lit, shade], [dark; 2], "{name}");
        } else {
            assert!(lit > dark + 20, "{name} takes the light: {dark} {lit}");
            assert!((shade - dark).abs() <= 1, "{name}: {dark} {shade} {lit}");
        }
    }
}

#[test]
fn light_between_surfaces_knows_which_of_them_are_in_shadow() {
    let mut cap = Capturer::new().unwrap();
    // A red wall beside a white floor. The lamp shines on the wall alone.
    let red = Material3d::pbr(Color::Rgba(Rgba::new(255, 40, 40, 255)));
    let wall = |material| {
        let DrawItem3d::Primitive {
            pose,
            scale,
            shape,
            cast_shadows,
            ..
        } = block([-30, 20, 0], [4, 40, 60])
        else {
            unreachable!()
        };
        DrawItem3d::Primitive {
            pose,
            scale,
            shape,
            material,
            cast_shadows,
        }
    };
    let eye = Eye([40, 50, 60], [-10, 0, 0]);
    let mut shot = |lamp: bool, screen: bool, reach: i32| {
        let mut items = vec![block([0, -1, 0], [200, 2, 200]), wall(red)];
        let lamp = if lamp { 900 } else { 0 };
        items.push(strong(&spot([40, 90, 0], [-28, 22, 0], 200, 7), lamp));
        if screen {
            items.push(block([26, 76, 0], [20, 2, 40]));
        }
        let mut list = shadowed(&shapes(eye, &items), 8);
        list.set_lighting(Lighting3d {
            contact: Fx::ZERO,
            reach: Fx::from_int(reach),
            ..Lighting3d::default()
        });
        let pixels = draw(&mut cap, &list).pixels;
        let [x, y] = eye.pixel([-24, 0, 0]);
        i32::from(pixels[(y * 160 + x) * 4])
    };
    let [dark, straight] = [shot(false, true, 4), shot(true, false, 0)];
    assert!(
        (straight - dark).abs() <= 1,
        "the lamp misses the floor there"
    );
    let [lit, shade] = [shot(true, false, 4), shot(true, true, 4)];
    assert!(lit > dark + 8, "the wall hands light on: {dark} {lit}");
    assert!((shade - dark).abs() <= 1, "{dark} {shade}");
}

#[test]
fn nothing_darkens_itself() {
    let mut cap = Capturer::new().unwrap();
    let ramp = |degrees: i32| DrawItem3d::Primitive {
        pose: game::d3::Pose3d {
            rot: QuatFx::from_axis_angle(Vec3Fx::Z, Angle::from_degrees(degrees)),
            ..pose([20, 0, 0])
        },
        scale: Vec3Fx::new(Fx::from_int(3), Fx::ratio(1, 5), Fx::from_int(5)),
        shape: Primitive3d::Box,
        material: grey(),
        cast_shadows: true,
    };
    let ball = DrawItem3d::Primitive {
        pose: pose([-20, 0, 0]),
        scale: Vec3Fx::splat(Fx::from_int(3)),
        shape: Primitive3d::Sphere,
        material: grey(),
        cast_shadows: true,
    };
    let floor = block([0, -1, 0], [60, 2, 60]);
    for (name, thing) in [
        ("floor", floor),
        ("ramp", ramp(50)),
        ("ramp", ramp(-50)),
        ("ball", ball),
    ] {
        for (height, outer) in [(25, 50), (25, 60), (120, 20), (400, 8)] {
            // Right from above, so that what the lamp does not see is not in the picture either.
            let eye = Eye([0, 70, 0], [0, 0, 0]);
            let lamp = spot([0, height, 0], [0, 0, 0], height * 2, outer);
            let list = shapes(eye, &[lamp, thing.clone()]);
            let [off, on] = [0, 8].map(|most| draw(&mut cap, &shadowed(&list, most)));
            assert_eq!([off.lamps.lamps, on.lamps.lamps], [0, 1]);
            let worst = apart(&off.pixels, &on.pixels);
            assert!(worst <= 2, "{name} from {height}, {outer} degrees: {worst}");
        }
    }
}

#[test]
fn a_model_in_clusters_casts_as_it_does_in_full() {
    let mut cap = Capturer::new().unwrap();
    let mut shot = |ball: usize| {
        let ball = item(BALLS[ball], at([0, 25, 0]), Fx::ONE, grey());
        let items = [
            spot([0, 80, 0], [0, 0, 0], 160, 30),
            block([0, -1, 0], [200, 2, 200]),
            ball,
        ];
        greens(
            &mut cap,
            EYE,
            &items,
            &[[12, 0, 0], [0, 0, -12], [20, 0, 0]],
        )
    };
    let [cut, full] = [shot(0), shot(1)];
    for found in [&cut, &full] {
        for [without, with, shadow] in &found[..2] {
            assert!(
                with > &(without + 20) && (shadow - without).abs() <= 1,
                "{found:?}"
            );
        }
        assert!((found[2][2] - found[2][1]).abs() <= 1, "{found:?}");
    }
}

#[test]
fn the_shadow_of_the_sun_stays_as_it_was() {
    let mut cap = Capturer::new().unwrap();
    // The lamp shines on the floor to the right, and the sun's shadow falls to the left.
    let items = [
        sun([-10, -10, 0], true),
        spot([30, 40, 0], [30, 0, 0], 80, 15),
        block([0, -1, 0], [200, 2, 200]),
        block([-10, 10, 0], [10, 20, 10]),
    ];
    let list = shapes(EYE, &items);
    let [off, on] = [0, 8].map(|most| draw(&mut cap, &shadowed(&list, most)));
    assert!(on.lamps.drawn == 1 && on.view.shadow_draws > off.view.shadow_draws);
    assert!(apart(&off.pixels, &on.pixels) <= 1);
}
