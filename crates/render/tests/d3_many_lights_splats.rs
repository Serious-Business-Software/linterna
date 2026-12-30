//! With the light setting, every light of a scene falls on clouds of splats that take light, and other clouds stay as
//! they are.

mod support {
    pub mod live_splats;
}
use assets3d::SplatExtras3d;
use fixed::Fx;
use game::d3::{
    DrawItem3d, DrawList3d, Light3dKind, Lighting3d, SplatCloud3dId, SplatGloss3d, SplatLight3d,
};
use render::capture::Capturer;
use render::d3::lit::{Of, derive};
use support::live_splats::*;

const LIT: Option<SplatLight3d> = Some(SplatLight3d {
    baked: Fx::ZERO,
    strength: Fx::ONE,
    gloss: SplatGloss3d::Packed,
});

fn grey_wall() -> SplatCloud3dId {
    pack(
        wall(60, 1.8, [180, 180, 180, 255]),
        &SplatExtras3d::default(),
    )
}

/// A grid of small lights in front of a cloud: `wide` times `wide` of them, near enough to see each by itself.
fn lights(list: &mut DrawList3d, wide: i32) {
    for i in 0..wide * wide {
        let place = |k: i32| (2 * k + 1) * 160 / wide - 160;
        let kind = Light3dKind::Point {
            pos: at(place(i % wide), place(i / wide), -270),
            range: Fx::ratio(1, 2),
        };
        let lamp = DrawItem3d::Light {
            kind,
            color: WHITE,
            intensity: Fx::from_int(4),
            shadows: false,
        };
        list.push(1, lamp);
    }
}

#[test]
fn the_shader_is_made_from_the_one_for_eight_lights_and_runs_on_webgl2() {
    let (text, many) = (Of::Splats.source(), derive(Of::Splats, Of::Splats.source()));
    let found = render::shader::portable_violations(&many);
    assert!(found.is_empty(), "{found:?}");
    assert!(!many.contains("var<storage"));
    for old in ["env.point_", "env.spot_", "i < 8u"] {
        assert!(text.contains(old) && !many.contains(old), "{old}");
    }
}

#[test]
fn every_one_of_many_lights_falls_on_a_cloud() {
    let mut cap = Capturer::new().unwrap();
    let id = grey_wall();
    let mut shot = |lighting: Option<Lighting3d>| {
        let mut list = seen_from(at(0, 0, 0), flat());
        lights(&mut list, 5);
        list.push(2, live(id, at(0, 0, -300), LIT));
        if let Some(lighting) = lighting {
            list.set_lighting(lighting);
        }
        let image = picture(&mut cap, &list);
        let place = |k: u32| 80 + (2 * k + 1) * 64 / 5 - 64;
        let spots = (0..25).filter(|i| image.pixel(place(i % 5), place(i / 5))[1] > 60);
        spots.count()
    };
    assert_eq!(shot(None), 8);
    assert_eq!(shot(Some(Lighting3d::LIGHTS_ONLY)), 25);
    // Also with light between near surfaces, whose shaders read the same lists.
    assert_eq!(shot(Some(Lighting3d::default())), 25);
    assert_eq!(shot(None), 8);
}

#[test]
fn few_lights_look_the_same_with_the_setting() {
    let mut cap = Capturer::new().unwrap();
    let id = pack(
        wall(60, 1.8, [180, 180, 180, 255]),
        &skin(1, (0..3_600).map(|_| 0)),
    );
    let mut list = seen_from(at(0, 0, 0), perspective());
    list.push(1, sun(way(40, -60, -100), true));
    lights(&mut list, 2);
    let bones = [moved(way(20, 0, 10))];
    push(&mut list, 2, live(id, at(0, 0, -300), LIT), &bones, true);
    let before = picture(&mut cap, &list);
    list.set_lighting(Lighting3d::LIGHTS_ONLY);
    let after = picture(&mut cap, &list);
    let (most, _) = apart(&before, &after, 0);
    assert!(most <= 1, "{most}");
}

#[test]
fn clouds_without_light_stay_as_they_are_and_make_no_pipeline() {
    let mut cap = Capturer::new().unwrap();
    let id = pack(
        wall(60, 1.8, [180, 90, 40, 255]),
        &skin(1, (0..3_600).map(|_| 0)),
    );
    let pipelines = |cap: &mut Capturer| cap.composer().d3().lighting_stats().pipelines;
    let mut list = seen_from(at(0, 0, 0), flat());
    lights(&mut list, 5);
    list.push(2, plain(id, at(-80, 0, -300)));
    push(
        &mut list,
        3,
        live(id, at(80, 0, -300), None),
        &[moved(way(0, 50, 0))],
        false,
    );
    let before = picture(&mut cap, &list);
    list.set_lighting(Lighting3d::LIGHTS_ONLY);
    let after = picture(&mut cap, &list);
    assert!(before.pixels == after.pixels);
    let without = pipelines(&mut cap);
    list.push(4, live(id, at(0, 0, -400), LIT));
    picture(&mut cap, &list);
    assert_eq!(pipelines(&mut cap), without + 1);
}
