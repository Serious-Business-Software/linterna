//! What goes into the maps of lamps, by the renderer's own counts.

mod support {
    pub mod lamps;
    pub mod packed_ball;
}

use fixed::{Angle, Fx, Vec3Fx};
use game::d3::{
    DrawItem3d, DrawList3d, LampShadows3d, ParticleBlend3d, ParticleCloud3d, ParticleDraw3d,
    ParticleLook3d,
};
use game::render::Detail;
use game::{DrawList, Rgba};
use render::capture::Capturer;
use render::d3::LampShadowStats3d;
use render::d3::detail::lamp_cost;
use support::lamps::{SIZE, at, block, camera, draw, grey, point, scene, shadowed, spot, sun};
use support::packed_ball::{BALLS, item};

/// Lamps that cast, maps drawn and maps that nothing in the picture looks at.
fn counts(stats: LampShadowStats3d) -> [u32; 3] {
    [stats.lamps, stats.drawn, stats.skipped]
}

#[test]
fn a_spot_lists_what_is_in_its_cone() {
    let mut cap = Capturer::new().unwrap();
    let list = scene(
        camera([0, 40, 100], [0, 10, 0]),
        &[
            spot([0, 60, 0], [0, 0, 0], 90, 20),
            block([0, -1, 0], [200, 2, 200]),
            block([0, 20, 0], [10, 10, 10]),
            block([50, 20, 0], [10, 10, 10]),
            block([0, 80, 0], [10, 10, 10]),
        ],
    );
    let without = draw(&mut cap, &list);
    assert_eq!(without.lamps, LampShadowStats3d::default());
    assert_eq!(without.view.shadow_draws, 0);
    let with = draw(&mut cap, &shadowed(&list, 8));
    assert_eq!(counts(with.lamps), [1, 1, 0]);
    // The ground and the box below the lamp. One is beside its cone, and one above it.
    assert_eq!(with.view.shadow_draws, 2);
    assert_eq!(with.view.draws, without.view.draws);
}

#[test]
fn each_map_of_a_point_lamp_lists_its_own_side() {
    let mut cap = Capturer::new().unwrap();
    let mut items = vec![point([0, 0, 0], 60)];
    for axis in 0..3 {
        for side in [-30, 30] {
            let mut place = [0; 3];
            place[axis] = side;
            items.push(block(place, [8, 8, 8]));
        }
    }
    let list = shadowed(&scene(camera([10, 20, 120], [0, 0, 0]), &items), 1);
    let drawn = draw(&mut cap, &list);
    assert_eq!(counts(drawn.lamps), [1, 6, 0]);
    assert_eq!(drawn.view.shadow_draws, 6);
    // A seventh box out of range is in none.
    items.push(block([0, 0, 70], [8, 8, 8]));
    let list = shadowed(&scene(camera([10, 20, 120], [0, 0, 0]), &items), 1);
    assert_eq!(draw(&mut cap, &list).view.shadow_draws, 6);
}

#[test]
fn what_the_camera_does_not_see_casts_when_light_reaches_it() {
    let mut cap = Capturer::new().unwrap();
    // The lamp and the box stand to the left of the picture, and the ground goes on into it.
    let items = [
        point([-60, 10, 0], 90),
        block([0, -1, 0], [300, 2, 300]),
        block([-50, 10, 0], [4, 12, 12]),
    ];
    let list = scene(camera([0, 20, 40], [0, 0, 0]), &items);
    let alone = draw(&mut cap, &list);
    assert_eq!([alone.view.parts, alone.view.hidden], [2, 1]);
    let with = draw(&mut cap, &shadowed(&list, 8));
    assert_eq!(with.lamps.lamps, 1);
    assert!(with.view.shadow_draws >= 3, "{:?}", with.view);
    // And with no light near it, nothing.
    let mut far = items.clone();
    far[2] = block([-250, 10, 0], [4, 12, 12]);
    let far = draw(
        &mut cap,
        &shadowed(&scene(camera([0, 20, 40], [0, 0, 0]), &far), 8),
    );
    assert!(far.view.shadow_draws < with.view.shadow_draws);
}

fn particle(lit: bool) -> DrawItem3d {
    DrawItem3d::Particles {
        cloud: ParticleCloud3d {
            origin: at([0, 0, -20]),
            stamp: 0,
            look: ParticleLook3d::Soft,
            sprite: None,
            stretch: Fx::ONE,
            blend: ParticleBlend3d::Alpha,
            lit,
            glow: Fx::ONE,
            soft_floor: None,
            particles: vec![ParticleDraw3d {
                serial: 0,
                offset: Vec3Fx::ZERO,
                velocity: Vec3Fx::ZERO,
                width: Fx::ONE,
                angle: Angle(0),
                color: Rgba::new(255, 255, 255, 255),
                frame: 0,
                born: None,
            }],
        },
    }
}

#[test]
fn a_map_that_nothing_in_the_picture_looks_at_is_left_out() {
    let mut cap = Capturer::new().unwrap();
    let items = |lamp: DrawItem3d| vec![lamp, block([0, -10, 0], [300, 2, 300])];
    let eye = camera([0, 0, 100], [0, 0, 0]);
    let mut behind = items(point([0, 0, 130], 80));
    let one = draw(&mut cap, &shadowed(&scene(eye, &behind), 8));
    assert_eq!(counts(one.lamps), [1, 1, 5]);
    // Particles are looked up at their middles, which can be out of the picture.
    behind.push(particle(false));
    let dark = draw(&mut cap, &shadowed(&scene(eye, &behind), 8));
    assert_eq!(counts(dark.lamps), [1, 1, 5]);
    behind.push(particle(true));
    let lit = draw(&mut cap, &shadowed(&scene(eye, &behind), 8));
    assert_eq!(counts(lit.lamps), [1, 6, 0]);
    // A wide cone leaves out the side behind it.
    let wide = items(spot([0, 20, 0], [0, 0, 0], 80, 75));
    let wide = draw(&mut cap, &shadowed(&scene(eye, &wide), 8));
    assert_eq!(counts(wide.lamps), [1, 5, 1]);
    // With everything drawn that is out of view, every map is too.
    cap.composer().d3_mut().draw_unseen(true);
    let all = draw(&mut cap, &shadowed(&scene(eye, &behind[..2]), 8));
    assert_eq!(counts(all.lamps), [1, 6, 0]);
    assert_eq!(all.view.shadow_draws, 6);
}

#[test]
fn the_map_of_the_sun_has_what_it_had() {
    let mut cap = Capturer::new().unwrap();
    let eye = camera([0, 30, 60], [0, 0, 0]);
    let draws = |cap: &mut Capturer, sun_casts: bool, most: u8| {
        let mut items = vec![
            sun([3, -10, -2], sun_casts),
            point([0, 15, 0], 40),
            block([0, -1, 0], [300, 2, 300]),
        ];
        items.extend((0..12).map(|i| block([i * 40 - 220, 10, i * 9 - 50], [8, 8, 8])));
        draw(cap, &shadowed(&scene(eye, &items), most)).view
    };
    let [none, sun, lamp, both] =
        [(false, 0), (true, 0), (false, 8), (true, 8)].map(|(s, l)| draws(&mut cap, s, l));
    assert_eq!(none.shadow_draws, 0);
    assert!(sun.shadow_draws > 2 && lamp.shadow_draws > 2);
    assert_eq!(both.shadow_draws, sun.shadow_draws + lamp.shadow_draws);
    let triangles = sun.shadow_triangles + lamp.shadow_triangles;
    assert_eq!(both.shadow_triangles, triangles);
    assert_eq!([both.parts, both.hidden], [sun.parts, sun.hidden]);
}

#[test]
fn a_large_part_is_cut_for_each_map() {
    let mut cap = Capturer::new().unwrap();
    let triangles = |cap: &mut Capturer, outer: i32| {
        let ball = item(BALLS[0], at([0, 0, 0]), Fx::from_int(3), grey());
        let items = [spot([0, 32, 0], [0, 0, 0], 90, outer), ball];
        let drawn = draw(
            cap,
            &shadowed(&scene(camera([0, 30, 90], [0, 0, 0]), &items), 1),
        );
        assert_eq!(drawn.lamps.lamps, 1);
        drawn.view.shadow_triangles
    };
    let (narrow, wide) = (triangles(&mut cap, 5), triangles(&mut cap, 55));
    assert!(narrow > 0 && narrow * 2 < wide, "{narrow} of {wide}");
}

#[test]
fn the_level_of_detail_limits_the_lamps() {
    let mut cap = Capturer::new().unwrap();
    let mut items = vec![block([0, -1, 0], [300, 2, 300])];
    // None is a tenth better than the next, so the weakest may not cast at all.
    items.extend((0..12).map(|i| point([i * 12 - 66, 10, 0], 10 + i * 2)));
    let list = scene(camera([0, 60, 90], [0, 0, 0]), &items);
    for detail in Detail::ALL {
        let most = lamp_cost(detail, false).lamps;
        cap.composer().set_detail(detail);
        let drawn = draw(&mut cap, &shadowed(&list, 255));
        assert!((1..=most).contains(&drawn.lamps.lamps), "{detail:?}");
        let fewer = draw(&mut cap, &shadowed(&list, 1));
        assert_eq!(fewer.lamps.lamps, 1);
    }
}

#[test]
fn a_frame_without_them_has_no_numbers_left() {
    let mut cap = Capturer::new().unwrap();
    let items = [point([0, 10, 0], 50), block([0, -1, 0], [99, 2, 99])];
    let list = scene(camera([0, 60, 90], [0, 0, 0]), &items);
    let mut two = shadowed(&list, 8);
    two.add_camera(camera([40, 60, 90], [0, 0, 0]));
    assert_eq!(draw(&mut cap, &two).lamps.lamps, 2, "one for each camera");
    assert_eq!(draw(&mut cap, &shadowed(&list, 8)).lamps.lamps, 1);
    assert_eq!(draw(&mut cap, &list).lamps, LampShadowStats3d::default());
    let mut empty = DrawList3d::new();
    empty.set_lamp_shadows(LampShadows3d::default());
    draw(&mut cap, &shadowed(&list, 8));
    cap.capture_3d(&empty, &DrawList::default(), SIZE).unwrap();
    let after = cap.composer().d3().lamp_shadow_stats();
    assert_eq!(after, LampShadowStats3d::default());
}
