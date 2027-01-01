//! What the shaders of scenes with more light have for shadows from lamps, and that a scene with lamp shadows alone is
//! drawn with them.

use fixed::{Fx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, LampShadows3d, Light3dKind, Lighting3d, Material3d, Pose3d,
    Primitive3d, Projection3d,
};
use game::{Color, DrawList};
use render::capture::Capturer;
use render::d3::lit::{Of, derive, near_light_wgsl};

const ALL: [Of; 6] = [
    Of::Shapes,
    Of::Models,
    Of::Skins,
    Of::Billboards,
    Of::Particles,
    Of::Splats,
];

#[test]
fn every_lit_shader_takes_its_lamps_through_their_shadows() {
    for of in ALL {
        let lit = derive(of, of.source());
        assert_eq!(lit.matches("fn lamp_light(").count(), 1, "{of:?}");
        assert_eq!(lit.matches("= lamp_light(").count(), 1, "{of:?}");
        // No light of a list gets past it.
        assert_eq!(lit.matches("light_at(found.at)").count(), 1, "{of:?}");
        assert!(lit.contains("lamp_light(light_at(found.at)"), "{of:?}");
        let found = render::shader::portable_violations(&lit);
        assert!(found.is_empty(), "{of:?}: {found:?}");
    }
}

#[test]
fn the_ordinary_shaders_know_nothing_of_it() {
    for of in ALL {
        assert!(!of.source().contains("lamp_"), "{of:?}");
    }
    assert!(!near_light_wgsl().contains("lamp_"));
}

/// A wall with twelve lamps before it, which is more than a scene without more light has.
fn scene(setting: impl Fn(&mut DrawList3d)) -> DrawList3d {
    let mut list = DrawList3d::new();
    let at = |x, y, z| WorldPos3::from_units(Fx::ratio(x, 10), Fx::ratio(y, 10), Fx::ratio(z, 10));
    list.set_camera(Camera3d::look_at(
        at(0, 0, 80),
        WorldPos3::ORIGIN,
        Vec3Fx::Y,
        Projection3d::Perspective {
            fov_y: fixed::Angle::from_degrees(60),
            near: Fx::ratio(1, 10),
            far: Fx::from_int(50),
        },
    ));
    let wall = DrawItem3d::Primitive {
        pose: Pose3d {
            pos: WorldPos3::ORIGIN,
            rot: fixed::QuatFx::IDENTITY,
        },
        scale: Vec3Fx::new(Fx::from_int(12), Fx::from_int(8), Fx::ONE),
        shape: Primitive3d::Box,
        material: Material3d::pbr(Color::White),
        cast_shadows: true,
    };
    list.push(1, wall);
    for i in 0..12 {
        let pos = at(i % 4 * 30 - 45, i / 4 * 25 - 25, 15);
        let lamp = DrawItem3d::Light {
            kind: Light3dKind::Point {
                pos,
                range: Fx::from_int(3),
            },
            color: Color::White,
            intensity: Fx::from_int(2),
            shadows: false,
        };
        list.push(2 + i as u32, lamp);
    }
    setting(&mut list);
    list
}

#[test]
fn a_scene_with_lamp_shadows_alone_has_all_its_lamps() {
    let mut cap = Capturer::new().unwrap();
    let mut draw = |setting: &dyn Fn(&mut DrawList3d)| {
        let picture = cap.capture_3d(&scene(setting), &DrawList::default(), [96, 64]);
        let lit = cap.composer().d3().lighting_stats().texture_bytes > 0;
        (picture.unwrap().pixels, lit)
    };
    let plain = draw(&|_| {});
    let lights = draw(&|list| list.set_lighting(Lighting3d::LIGHTS_ONLY));
    let shadows = draw(&|list| list.set_lamp_shadows(LampShadows3d::default()));
    assert!(!plain.1 && lights.1 && shadows.1);
    assert!(shadows.0 == lights.0 && shadows.0 != plain.0);
    assert!(draw(&|_| {}) == plain, "and it goes again");
}
