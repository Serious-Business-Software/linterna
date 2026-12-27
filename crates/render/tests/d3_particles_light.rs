//! Clouds of ragged puffs, and particles in the light, in fog, on a floor and right in front of the camera.

use fixed::{Angle, Fx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, Environment3d, Fog3d, Light3dKind, ParticleBlend3d,
    ParticleCloud3d, ParticleDraw3d, ParticleLook3d, Projection3d, Sky3d, Tonemap3d,
};
use game::{Color, DrawList, Rgba};
use render::capture::Capturer;
use render::readback::RgbaImage;

const SIZE: [u32; 2] = [96, 96];
const WHITE: Rgba = Rgba::new(255, 255, 255, 255);

fn at(x: i32, y: i32, z: i32) -> Vec3Fx {
    Vec3Fx::new(Fx::from_int(x), Fx::from_int(y), Fx::from_int(z))
}

fn environment(sky: u8) -> Environment3d {
    Environment3d {
        sky: Sky3d::Solid(Color::Rgba(Rgba::new(sky, sky, sky, 255))),
        ambient_intensity: Fx::ZERO,
        fog: None,
        tonemap: Tonemap3d::None,
    }
}

/// One dot `width` wide, `distance` in front of the camera.
fn dot(distance: Fx, width: i32) -> ParticleCloud3d {
    ParticleCloud3d {
        origin: WorldPos3::ORIGIN,
        stamp: 0,
        look: ParticleLook3d::Soft,
        sprite: None,
        stretch: Fx::ONE,
        blend: ParticleBlend3d::Alpha,
        lit: false,
        glow: Fx::ONE,
        soft_floor: None,
        particles: vec![ParticleDraw3d {
            serial: 0,
            offset: Vec3Fx::new(Fx::ZERO, Fx::ZERO, Fx::ZERO.sub(distance)),
            velocity: Vec3Fx::ZERO,
            width: Fx::from_int(width),
            angle: Angle(0),
            color: WHITE,
            frame: 0,
            born: None,
        }],
    }
}

fn picture(
    cloud: ParticleCloud3d,
    environment: Environment3d,
    light: Option<Light3dKind>,
) -> RgbaImage {
    let mut list = DrawList3d::new();
    let ahead = WorldPos3::ORIGIN.offset(at(0, 0, -10));
    let projection = Projection3d::Perspective {
        fov_y: Angle::from_degrees(90),
        near: Fx::ratio(1, 10),
        far: Fx::from_int(100),
    };
    list.set_camera(Camera3d::look_at(
        WorldPos3::ORIGIN,
        ahead,
        Vec3Fx::Y,
        projection,
    ));
    list.set_environment(environment);
    list.push(1, DrawItem3d::Particles { cloud });
    if let Some(kind) = light {
        list.push(
            2,
            DrawItem3d::Light {
                kind,
                color: Color::Rgba(WHITE),
                intensity: Fx::from_int(2),
                shadows: false,
            },
        );
    }
    let mut capturer = Capturer::new().unwrap();
    capturer
        .capture_3d(&list, &DrawList::default(), SIZE)
        .unwrap()
}

/// How bright it is `x` and `y` pixels from the middle.
fn bright(image: &RgbaImage, x: i32, y: i32) -> u8 {
    image.pixel((48 + x) as u32, (48 + y) as u32)[1]
}

fn lit(cloud: ParticleCloud3d) -> ParticleCloud3d {
    ParticleCloud3d { lit: true, ..cloud }
}

#[test]
fn only_lit_particles_pick_up_the_sun_and_on_its_side() {
    let from_above = Some(Light3dKind::Directional {
        direction: at(0, -1, 0),
    });
    let five = Fx::from_int(5);
    let unlit = picture(dot(five, 6), environment(0), from_above);
    assert_eq!(bright(&unlit, 0, -10), bright(&unlit, 0, 9));
    let sunny = picture(lit(dot(five, 6)), environment(0), from_above);
    assert!(bright(&sunny, 0, -10) > bright(&sunny, 0, 9) + 25);
    let dark = picture(
        lit(dot(five, 6)),
        environment(0),
        Some(Light3dKind::Point {
            pos: WorldPos3::ORIGIN.offset(at(0, 0, 50)),
            range: Fx::ONE,
        }),
    );
    assert!(bright(&dark, 0, 0) < 8, "a light out of reach");
}

#[test]
fn lit_particles_pick_up_lamps_and_the_sky() {
    let five = Fx::from_int(5);
    let lamp = |x| {
        let pos = WorldPos3::ORIGIN.offset(at(x, 0, -4));
        let kind = Light3dKind::Point {
            pos,
            range: Fx::from_int(12),
        };
        picture(lit(dot(five, 6)), environment(0), Some(kind))
    };
    let (left, right) = (lamp(-2), lamp(2));
    assert!(bright(&left, -10, 0) > bright(&left, 9, 0) + 10);
    assert!(bright(&right, 9, 0) > bright(&right, -10, 0) + 10);
    let sky = Environment3d {
        ambient_intensity: Fx::ONE,
        ..environment(120)
    };
    let night = environment(120);
    let far_lamp = Some(Light3dKind::Point {
        pos: WorldPos3::ORIGIN.offset(at(0, 0, 50)),
        range: Fx::ONE,
    });
    let by_day = bright(&picture(lit(dot(five, 6)), sky, far_lamp), 0, 0);
    let by_night = bright(&picture(lit(dot(five, 6)), night, far_lamp), 0, 0);
    assert!(by_day > by_night + 40, "{by_day} {by_night}");
}

#[test]
fn fog_hides_far_particles_and_dims_glowing_ones() {
    let foggy = Environment3d {
        fog: Some(Fog3d {
            color: Color::Rgba(Rgba::new(60, 60, 60, 255)),
            density: Fx::ONE,
            start_dist: Fx::from_int(4),
            height_falloff: Fx::ZERO,
        }),
        ..environment(60)
    };
    let seen = |blend, distance: i32| {
        let cloud = ParticleCloud3d {
            blend,
            ..dot(Fx::from_int(distance), distance)
        };
        bright(&picture(cloud, foggy, None), 0, 0)
    };
    for blend in [ParticleBlend3d::Alpha, ParticleBlend3d::Add] {
        assert!(seen(blend, 3) > 230, "in front of the fog");
        assert!(seen(blend, 20).abs_diff(60) < 6, "lost in the fog");
        let half_way = seen(blend, 5);
        assert!(half_way > 100 && half_way < 225, "{half_way}");
    }
}

#[test]
fn particles_fade_out_towards_a_soft_floor() {
    let five = Fx::from_int(5);
    let mut cloud = dot(five, 6);
    let hard = picture(cloud.clone(), environment(0), None);
    cloud.soft_floor = Some([Fx::ZERO, Fx::ONE]);
    let soft = picture(cloud, environment(0), None);
    // A unit is about ten pixels here. Nothing changes from a unit above the floor, and nothing is left below it.
    assert_eq!(bright(&soft, 0, -13), bright(&hard, 0, -13));
    assert!(bright(&soft, 0, -4) + 15 < bright(&hard, 0, -4));
    assert!(bright(&soft, 0, -4) > 60);
    assert_eq!(bright(&soft, 0, 3), 0);
    assert!(bright(&hard, 0, 3) > 200);
}

#[test]
fn a_particle_at_the_camera_fades_instead_of_filling_the_picture() {
    let seen = |distance| bright(&picture(dot(distance, 2), environment(0), None), 0, 0);
    let (far, close, touching) = (
        seen(Fx::from_int(2)),
        seen(Fx::ratio(3, 4)),
        seen(Fx::ratio(1, 8)),
    );
    assert!(far > 245);
    assert!(
        close < far - 40 && close > touching + 40,
        "{far} {close} {touching}"
    );
    assert!(touching < 90, "{touching}");
}

fn puff(serial: u64, angle: Angle) -> RgbaImage {
    let mut cloud = dot(Fx::from_int(5), 6);
    cloud.look = ParticleLook3d::Puff;
    (cloud.particles[0].serial, cloud.particles[0].angle) = (serial, angle);
    picture(cloud, environment(0), None)
}

#[test]
fn puffs_are_ragged_and_differ() {
    let ring = |image: &RgbaImage| {
        let spots = [(16, 0), (11, 11), (0, 16), (-11, 11), (-16, 0), (-11, -11)];
        spots.map(|(x, y)| bright(image, x, y))
    };
    let one = puff(0, Angle(0));
    assert!(bright(&one, 0, 0) > 170);
    let around = ring(&one);
    let (least, most) = (around.iter().min().unwrap(), around.iter().max().unwrap());
    assert!(most - least > 15, "{around:?}");
    assert!((1..12).any(|serial| ring(&puff(serial, Angle(0))) != around));
    assert_eq!(bright(&one, 27, 27), 0, "no corners");
}

#[test]
fn a_turned_particle_turns_the_right_way() {
    let (straight, turned) = (puff(0, Angle(0)), puff(0, Angle::from_degrees(90)));
    for (x, y) in [(8, 3), (3, -10), (-11, 5)] {
        // A quarter turn against the clock takes a pixel from (x, y), y down, to (y, -x).
        let (from, to) = (bright(&straight, x, y), bright(&turned, y, -x - 1));
        assert!(from.abs_diff(to) < 14, "{from} {to}");
    }
}
