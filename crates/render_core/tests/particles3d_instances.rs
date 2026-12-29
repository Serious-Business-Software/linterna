//! A cloud of particles becomes instances that move smoothly, are in order, and thin out evenly.

use fixed::{Angle, Fx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, ParticleBlend3d, ParticleCloud3d, ParticleDraw3d,
    ParticleLook3d, Projection3d,
};
use game::{Atlas, AtlasRect, AtlasSprite, Rgba, SpriteId};
use render_core::frame3d::build_frames_3d;
use render_core::particles3d::{ParticleBatch3d, ParticleInstance3d};

static ATLAS: Atlas = Atlas {
    pages: &[],
    sprites: &[AtlasSprite::new("spark", 0, 2)],
    rects: &[
        AtlasRect::new(0, 4, 0, 8, 6),
        AtlasRect::new(1, 12, 2, 5, 7),
    ],
};

const BACKWARD: [f32; 3] = [0.0, 0.0, 1.0];

fn v(x: i32, y: i32, z: i32) -> Vec3Fx {
    Vec3Fx::new(Fx::from_int(x), Fx::from_int(y), Fx::from_int(z))
}

fn particle(serial: u64, offset: Vec3Fx) -> ParticleDraw3d {
    ParticleDraw3d {
        serial,
        offset,
        velocity: Vec3Fx::ZERO,
        width: Fx::ONE,
        angle: Angle(0),
        color: Rgba::new(255, 255, 255, 255),
        frame: 0,
        born: None,
    }
}

fn cloud(particles: Vec<ParticleDraw3d>) -> ParticleCloud3d {
    ParticleCloud3d {
        origin: WorldPos3::ORIGIN,
        stamp: 7,
        look: ParticleLook3d::Soft,
        sprite: None,
        stretch: Fx::ONE,
        blend: ParticleBlend3d::Alpha,
        lit: false,
        glow: Fx::ONE,
        soft_floor: None,
        particles,
    }
}

/// A list seen from `eye`, looking along negative z.
fn list(eye: Vec3Fx, cloud: ParticleCloud3d) -> DrawList3d {
    let eye = WorldPos3::ORIGIN.offset(eye);
    let mut list = DrawList3d::new();
    list.set_camera(Camera3d::look_at(
        eye,
        eye.offset(v(0, 0, -10)),
        Vec3Fx::Y,
        Projection3d::Perspective {
            fov_y: Angle::from_degrees(60),
            near: Fx::ratio(1, 10),
            far: Fx::from_int(100),
        },
    ));
    list.push(5, DrawItem3d::Particles { cloud });
    list
}

fn batch(lists: [&DrawList3d; 2], t: f32) -> ParticleBatch3d {
    let mut frames = build_frames_3d(lists[0], lists[1], t, [64, 64]);
    assert_eq!(frames[0].particles.len(), 1);
    frames[0].particles.remove(0)
}

fn instances(lists: [&DrawList3d; 2], t: f32) -> Vec<ParticleInstance3d> {
    let mut out = Vec::new();
    batch(lists, t).instances(lists, BACKWARD, 1.0, &mut out);
    out
}

fn close(a: [f32; 4], b: [f32; 4]) {
    assert!((0..4).all(|i| (a[i] - b[i]).abs() < 1e-3), "{a:?} {b:?}");
}

#[test]
fn a_particle_moves_smoothly_between_ticks() {
    let mut from = particle(3, v(0, 0, -4));
    from.angle = Angle::from_degrees(350);
    from.color = Rgba::new(100, 0, 0, 255);
    let mut to = particle(3, v(2, 0, -4));
    to.angle = Angle::from_degrees(10);
    to.width = Fx::from_int(3);
    to.color = Rgba::new(200, 0, 0, 155);
    let (a, b) = (
        list(v(0, 0, 0), cloud(vec![from])),
        list(v(0, 0, 0), cloud(vec![to])),
    );
    let drawn = instances([&a, &b], 0.5);
    close(drawn[0].place, [1.0, 0.0, -4.0, 1.0]);
    let turn = drawn[0].axis[3].rem_euclid(std::f32::consts::TAU);
    assert!(!(0.01..6.27).contains(&turn), "the short way round: {turn}");
    assert_eq!(drawn[0].color, [150, 0, 0, 205]);
    // The camera and the emitter both move, and the particle stays where it is in the world.
    let mut moved = cloud(vec![particle(3, v(-2, 0, -4))]);
    moved.origin = WorldPos3::ORIGIN.offset(v(2, 0, 0));
    let still = list(v(0, 0, 0), cloud(vec![particle(3, v(0, 0, -4))]));
    let later = list(v(4, 0, 0), moved);
    close(
        instances([&still, &later], 0.25)[0].place,
        [-1.0, 0.0, -4.0, 0.5],
    );
}

#[test]
fn a_new_particle_appears_when_it_is_born_and_never_slides() {
    let old = list(v(0, 0, 0), cloud(vec![particle(3, v(50, 0, -4))]));
    let mut new = particle(4, v(1, 0, -4));
    (new.velocity, new.born) = (v(2, 0, 0), Some(Fx::ratio(1, 2)));
    let now = list(v(0, 0, 0), cloud(vec![new]));
    assert!(instances([&old, &now], 0.25).is_empty());
    close(instances([&old, &now], 0.5)[0].place, [0.0, 0.0, -4.0, 0.5]);
    close(instances([&old, &now], 1.0)[0].place, [1.0, 0.0, -4.0, 0.5]);
    // One that is not new, but was not drawn before, is simply where it is.
    let known = list(v(0, 0, 0), cloud(vec![particle(4, v(1, 0, -4))]));
    close(
        instances([&old, &known], 0.25)[0].place,
        [1.0, 0.0, -4.0, 0.5],
    );
}

#[test]
fn another_emitter_with_the_same_id_is_not_blended_with() {
    let old = list(v(0, 0, 0), cloud(vec![particle(3, v(50, 0, -4))]));
    let mut other = cloud(vec![particle(3, v(1, 0, -4))]);
    other.stamp = 8;
    let now = list(v(0, 0, 0), other);
    assert_eq!(batch([&old, &now], 0.5).previous, None);
    close(instances([&old, &now], 0.5)[0].place, [1.0, 0.0, -4.0, 0.5]);
}

#[test]
fn covering_particles_are_drawn_from_the_farthest_to_the_nearest() {
    let depths = [-3, -9, 2, -1, -30, -9];
    let particles = || (0..6).map(|n| particle(n, v(n as i32, 0, depths[n as usize])));
    let now = list(v(0, 0, 0), cloud(particles().collect()));
    let order = |list: &DrawList3d| {
        let drawn = instances([list, list], 1.0);
        drawn.iter().map(|i| i.place[0] as u32).collect::<Vec<_>>()
    };
    assert_eq!(order(&now), [4, 1, 5, 0, 3, 2]);
    let mut glowing = cloud(particles().collect());
    glowing.blend = ParticleBlend3d::Add;
    assert_eq!(order(&list(v(0, 0, 0), glowing)), [0, 1, 2, 3, 4, 5]);
}

#[test]
fn the_batch_knows_its_depth_and_its_floor() {
    let mut low = cloud(vec![particle(1, v(0, 0, -2)), particle(2, v(0, 0, -6))]);
    low.soft_floor = Some([Fx::ONE, Fx::ratio(1, 2)]);
    let mut high = low.clone();
    high.soft_floor = Some([Fx::from_int(3), Fx::ratio(1, 2)]);
    let (a, b) = (list(v(0, 5, 0), low), list(v(0, 5, 0), high));
    let batch = batch([&a, &b], 0.5);
    assert!((batch.cam_space_z + 4.0).abs() < 1e-3);
    assert_eq!(batch.floor, Some([-3.0, 0.5]));
    assert_eq!((batch.draw_id, batch.item_index), (5, 0));
    let none = list(v(0, 0, 0), cloud(Vec::new()));
    assert!(
        build_frames_3d(&none, &none, 1.0, [64, 64])[0]
            .particles
            .is_empty()
    );
}

#[test]
fn looks_pick_their_picture() {
    let mut p = particle(1, v(0, 0, -4));
    p.velocity = v(0, 2, 0);
    p.frame = 1;
    let picture = |change: fn(&mut ParticleCloud3d)| {
        let mut cloud = cloud(vec![p]);
        change(&mut cloud);
        let now = list(v(0, 0, 0), cloud);
        let drawn = instances([&now, &now], 1.0)[0];
        (drawn.rect, drawn.page, drawn.axis[1])
    };
    let whole = [0, 0, 64, 64];
    assert_eq!(picture(|_| ()), (whole, 0, 0.0));
    let streak = picture(|c| c.look = ParticleLook3d::Streak);
    assert_eq!(streak, (whole, 0, 1.0));
    let puff = picture(|c| c.look = ParticleLook3d::Puff);
    assert!((1..=4).contains(&puff.1));
    let sprite = picture(|c| c.sprite = Some(SpriteId::new(&ATLAS, 0)));
    assert_eq!(sprite, ([12, 2, 5, 7], 1, 0.0));
}

#[test]
fn fewer_particles_keep_their_total_and_none_pops() {
    let faint = |n: u64| {
        let mut p = particle(n, v(0, 0, -4));
        p.color.a = 20;
        p
    };
    for blend in [ParticleBlend3d::Alpha, ParticleBlend3d::Add] {
        let drawn = |count: u64, keep: f32| {
            let mut cloud = cloud((0..count).map(faint).collect());
            cloud.blend = blend;
            let now = list(v(0, 0, 0), cloud);
            let mut out = Vec::new();
            let gain = batch([&now, &now], 1.0).instances([&now, &now], BACKWARD, keep, &mut out);
            let light: f32 = out.iter().map(|i| f32::from(i.color[3])).sum();
            (out.len() as f32, light * gain)
        };
        let (all, light) = drawn(4000, 1.0);
        assert_eq!(all, 4000.0);
        let (some, same_light) = drawn(4000, 0.35);
        assert!((some / all - 0.35).abs() < 0.03, "{some}");
        assert!(
            (same_light / light - 1.0).abs() < 0.12,
            "{same_light} {light}"
        );
        // A small cloud keeps enough to read, and one of 32 keeps them all.
        assert_eq!(drawn(32, 0.1), drawn(32, 1.0));
        assert!((15.0..50.0).contains(&drawn(1000, 0.001).0));
    }
}

#[test]
fn lookup_matches_first_cloud_of_the_right_type_and_skips_snapped_items() {
    let make = || cloud(vec![particle(0, Vec3Fx::ZERO)]);
    let item = || DrawItem3d::Particles { cloud: make() };
    let mut old = list(Vec3Fx::ZERO, make());
    old.push(
        7,
        DrawItem3d::Light {
            kind: game::d3::Light3dKind::Directional {
                direction: Vec3Fx::Y,
            },
            color: game::Color::White,
            intensity: Fx::ONE,
            shadows: false,
        },
    );
    old.push(7, item());
    old.push(8, item());
    old.push(7, item());
    let mut now = list(Vec3Fx::ZERO, make());
    now.push(8, item());
    now.push(7, item());
    now.push_snapped(7, item());
    now.push(9, item());
    let frames = build_frames_3d(&old, &now, 0.5, [64, 64]);
    let indices: Vec<_> = frames[0].particles.iter().map(|b| b.previous).collect();
    assert_eq!(indices, [Some(0), Some(3), Some(2), None, None]);
}
