//! Tongues of flame, and smoke that meets the ground without a hard edge.

use fixed::{Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, Emitter3d, Emitter3dConfig, Environment3d, Material3d,
    ParticleBlend3d, ParticleCloud3d, ParticleDraw3d, ParticleLook3d, Pose3d, Primitive3d,
    Projection3d, Sky3d, Tonemap3d,
};
use game::{Color, DrawList, Rgba};
use render::capture::Capturer;
use render::readback::RgbaImage;

const SIZE: [u32; 2] = [160, 120];

fn units(x: i32, y: i32, z: i32) -> Vec3Fx {
    Vec3Fx::new(Fx::from_int(x), Fx::from_int(y), Fx::from_int(z))
}

/// `list` in the dark, from five units in front of a place one unit up and a little above it.
fn picture(mut list: DrawList3d) -> RgbaImage {
    let target = WorldPos3::ORIGIN.offset(units(0, 1, 0));
    list.set_camera(Camera3d::look_at(
        target.offset(units(0, 1, 5)),
        target,
        Vec3Fx::Y,
        Projection3d::Perspective {
            fov_y: Angle::from_degrees(50),
            near: Fx::ratio(1, 10),
            far: Fx::from_int(100),
        },
    ));
    list.set_environment(Environment3d {
        sky: Sky3d::Solid(Color::Rgba(Rgba::new(0, 0, 0, 255))),
        ambient_intensity: Fx::ZERO,
        fog: None,
        tonemap: Tonemap3d::None,
    });
    let mut capturer = Capturer::new().unwrap();
    capturer
        .capture_3d(&list, &DrawList::default(), SIZE)
        .unwrap()
}

/// How many pixels of each row are at all bright, from the top.
fn widths(image: &RgbaImage) -> Vec<usize> {
    let row = |y| (0..SIZE[0]).filter(|x| image.pixel(*x, y)[0] > 40).count();
    (0..SIZE[1]).map(row).collect()
}

fn flame(serial: u64, up: i32) -> DrawList3d {
    let mut list = DrawList3d::new();
    let cloud = ParticleCloud3d {
        origin: WorldPos3::ORIGIN,
        stamp: 0,
        look: ParticleLook3d::Flame,
        sprite: None,
        stretch: Fx::ONE,
        blend: ParticleBlend3d::Add,
        lit: false,
        glow: Fx::ONE,
        soft_floor: None,
        particles: vec![ParticleDraw3d {
            serial,
            offset: units(0, 1, 0),
            velocity: units(0, up, 0),
            width: Fx::ONE,
            angle: Angle(0),
            color: Rgba::new(255, 255, 255, 255),
            frame: 0,
            born: None,
        }],
    };
    list.push(1, DrawItem3d::Particles { cloud });
    list
}

#[test]
fn a_flame_is_tall_with_a_wide_foot_and_a_thin_tip_the_way_it_moves() {
    for serial in 0..12 {
        let rows = widths(&picture(flame(serial, 1)));
        let lit: Vec<usize> = rows.into_iter().filter(|w| *w > 0).collect();
        let widest = *lit.iter().max().unwrap();
        assert!(lit.len() * 2 > widest * 3, "{serial}: tall, {lit:?}");
        let third = lit.len() / 3;
        let sum = |rows: &[usize]| rows.iter().sum::<usize>();
        let (tip, foot) = (sum(&lit[..third]), sum(&lit[lit.len() - third..]));
        assert!(foot * 2 > tip * 3, "{serial}: {tip} above and {foot} below");
    }
    let down: Vec<usize> = widths(&picture(flame(0, -1)));
    let lit: Vec<usize> = down.into_iter().filter(|w| *w > 0).collect();
    let half = lit.len() / 2;
    assert!(lit[..half].iter().sum::<usize>() > lit[half..].iter().sum::<usize>());
}

#[test]
fn a_flame_is_brightest_inside_and_redder_at_its_edge() {
    let image = picture(flame(0, 1));
    let row = (0..SIZE[1])
        .max_by_key(|y| widths(&image)[*y as usize])
        .unwrap();
    let pixels: Vec<[u8; 4]> = (0..SIZE[0]).map(|x| image.pixel(x, row)).collect();
    let core = pixels.iter().max_by_key(|p| p[1]).unwrap();
    let edge = pixels.iter().find(|p| p[0] > 40).unwrap();
    assert!(core[2] > 200, "white inside: {core:?}");
    assert!(edge[0] > edge[2] + edge[2] / 4, "red outside: {edge:?}");
}

/// The biggest step between two pixels one above the other in the smoke of an explosion over black ground.
fn hardest_edge(soft: bool) -> u8 {
    let [_, _, mut smoke] = Emitter3dConfig::explosion();
    smoke.lit = false;
    if !soft {
        smoke.floor = None;
    }
    let mut emitter = Emitter3d::new(&smoke, WorldPos3::ORIGIN.offset(units(0, 1, 0))).unwrap();
    emitter.burst(smoke.cap);
    for tick in 0..50 {
        emitter.tick(1, tick, 0);
    }
    let mut list = DrawList3d::new();
    let ground = DrawItem3d::Primitive {
        pose: Pose3d {
            pos: WorldPos3::ORIGIN.offset(units(0, -1, 0)),
            rot: QuatFx::IDENTITY,
        },
        scale: units(60, 2, 60),
        shape: Primitive3d::Box,
        material: Material3d::pbr(Color::Rgba(Rgba::new(0, 0, 0, 255))),
        cast_shadows: false,
    };
    list.push(1, ground);
    emitter.draw(&mut list, 2);
    let image = picture(list);
    let steps = (0..SIZE[0]).flat_map(|x| {
        let image = &image;
        (1..SIZE[1]).map(move |y| image.pixel(x, y)[1].abs_diff(image.pixel(x, y - 1)[1]))
    });
    steps.max().unwrap()
}

#[test]
fn the_smoke_of_an_explosion_fades_into_the_ground() {
    let (soft, cut) = (hardest_edge(true), hardest_edge(false));
    assert!(cut > 40, "without its floor the ground cuts it: {cut}");
    assert!(soft * 2 < cut, "{soft} with a soft floor, {cut} without");
}
