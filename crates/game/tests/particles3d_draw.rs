//! An emitter draws all its particles as one item, and how they look never reaches the simulation.

use fixed::{Angle, Fx, WorldPos3};
use game::d3::{
    DrawItem3d, DrawList3d, EmitShape3d, Emitter3d, Emitter3dConfig, Floor3d, ParticleBlend3d,
    ParticleCloud3d, ParticleLook3d,
};
use game::{Atlas, AtlasRect, AtlasSprite, Color, Rgba, SpriteId, StateHasher};

static ATLAS: Atlas = Atlas {
    pages: &[],
    sprites: &[AtlasSprite::new("flame", 0, 4)],
    rects: &[
        AtlasRect::new(0, 0, 0, 8, 8),
        AtlasRect::new(0, 8, 0, 8, 8),
        AtlasRect::new(0, 16, 0, 8, 8),
        AtlasRect::new(0, 24, 0, 8, 8),
    ],
};

fn s(text: &str) -> String {
    text.to_string()
}

/// Particles that live five ticks.
fn config() -> Emitter3dConfig {
    Emitter3dConfig {
        spawn_rate: s("0"),
        lifetime: [5, 5],
        size: vec![s("1"), s("3"), s("0")],
        colors: vec![
            Color::Rgba(Rgba::new(200, 100, 0, 255)),
            Color::Rgba(Rgba::new(0, 100, 200, 55)),
        ],
        ..Emitter3dConfig::default()
    }
}

fn cloud(emitter: &Emitter3d) -> Option<ParticleCloud3d> {
    let mut list = DrawList3d::new();
    emitter.draw(&mut list, 77);
    let (id, snapped, item) = list.items().first()?.clone();
    assert_eq!((list.items().len(), id, snapped), (1, 77, false));
    match item {
        DrawItem3d::Particles { cloud } => Some(cloud),
        other => panic!("{other:?}"),
    }
}

/// The cloud at each age of one burst of `count` particles.
fn life(config: &Emitter3dConfig, count: u32) -> Vec<ParticleCloud3d> {
    let place = WorldPos3::from_units(Fx::from_int(3), Fx::ONE, Fx::ZERO);
    let mut emitter = Emitter3d::new(config, place).unwrap();
    emitter.burst(count);
    let mut clouds = Vec::new();
    for tick in 0..config.lifetime[1] {
        emitter.tick(1, tick, 0);
        clouds.push(cloud(&emitter).unwrap());
    }
    emitter.tick(1, config.lifetime[1], 0);
    assert!(cloud(&emitter).is_none(), "an empty emitter draws nothing");
    clouds
}

#[test]
fn width_and_colour_blend_over_life() {
    let clouds = life(&config(), 1);
    let width = clouds.iter().map(|c| c.particles[0].width);
    let half = |n| Fx::ratio(n, 2);
    assert_eq!(width.collect::<Vec<_>>(), [2, 4, 6, 3, 0].map(half));
    let color = clouds.iter().map(|c| c.particles[0].color);
    let expected = [
        Rgba::new(200, 100, 0, 255),
        Rgba::new(150, 100, 50, 205),
        Rgba::new(100, 100, 100, 155),
        Rgba::new(50, 100, 150, 105),
        Rgba::new(0, 100, 200, 55),
    ];
    assert_eq!(color.collect::<Vec<_>>(), expected);
}

#[test]
fn only_new_particles_say_when_they_were_born() {
    let clouds = life(&config(), 20);
    assert!(clouds[0].particles.iter().all(|p| p.born.is_some()));
    for cloud in &clouds[1..] {
        assert!(cloud.particles.iter().all(|p| p.born.is_none()));
        assert_eq!(cloud.stamp, clouds[0].stamp);
        let serials: Vec<u64> = cloud.particles.iter().map(|p| p.serial).collect();
        assert_eq!(serials, (0..20).collect::<Vec<_>>());
    }
}

#[test]
fn particles_differ_in_width_angle_and_spin_and_keep_it() {
    let varied = Emitter3dConfig {
        size: vec![s("2")],
        size_jitter: s("0.5"),
        spin: [s("-10"), s("10")],
        random_angle: true,
        ..config()
    };
    let clouds = life(&varied, 60);
    let first = &clouds[0].particles;
    let widths = || first.iter().map(|p| p.width);
    assert!(widths().min() < Some(Fx::ratio(12, 10)) && widths().min() >= Some(Fx::ONE));
    assert!(widths().max() > Some(Fx::ratio(18, 10)) && widths().max() <= Some(Fx::from_int(2)));
    let quarter = |p: &game::d3::ParticleDraw3d| p.angle.0 >> 30;
    assert!((0..4).all(|q| first.iter().any(|p| quarter(p) == q)));
    let mut ways = [0, 0];
    for n in 0..60 {
        let at = |tick: usize| clouds[tick].particles[n];
        let turn = at(1).angle.0.wrapping_sub(at(0).angle.0);
        assert_eq!(at(4).angle.0.wrapping_sub(at(3).angle.0), turn);
        assert!(Angle(turn).to_degrees_fx().abs() <= Fx::from_int(361));
        ways[usize::from(turn as i32 > 0)] += 1;
        assert_eq!(at(0).width, at(4).width);
    }
    assert!(ways[0] > 10 && ways[1] > 10, "{ways:?}");
}

#[test]
fn a_sprite_plays_by_ticks_or_once_over_life() {
    let frames = |sprite_ticks, sprite| {
        let config = Emitter3dConfig {
            lifetime: [8, 8],
            sprite_ticks,
            sprite,
            ..config()
        };
        let frames = life(&config, 1).into_iter().map(|c| {
            assert_eq!(c.sprite, sprite);
            c.particles[0].frame
        });
        frames.collect::<Vec<u16>>()
    };
    let flame = Some(SpriteId::new(&ATLAS, 0));
    assert_eq!(frames(1, flame), [0, 1, 2, 3, 0, 1, 2, 3]);
    assert_eq!(frames(3, flame), [0, 0, 0, 1, 1, 1, 2, 2]);
    assert_eq!(frames(0, flame), [0, 0, 1, 1, 2, 2, 3, 3]);
    assert_eq!(frames(1, None), [0; 8]);
}

#[test]
fn the_look_is_carried_to_the_cloud_and_not_to_the_hash() {
    let plain = Emitter3dConfig {
        floor: Some(Floor3d::default()),
        ..config()
    };
    let fancy = Emitter3dConfig {
        look: ParticleLook3d::Streak,
        stretch: s("3"),
        blend: ParticleBlend3d::Add,
        lit: true,
        glow: s("4"),
        colors: vec![Color::Red],
        size: vec![s("9")],
        size_jitter: s("1"),
        spin: [s("1"), s("2")],
        random_angle: true,
        sprite_ticks: 1,
        sprite: Some(SpriteId::new(&ATLAS, 0)),
        floor: Some(Floor3d {
            height: s("0"),
            soft: s("0.5"),
            ..Floor3d::default()
        }),
        ..config()
    };
    let hash = |config: &Emitter3dConfig| {
        let mut emitter = Emitter3d::new(config, WorldPos3::ORIGIN).unwrap();
        emitter.burst(9);
        emitter.tick(1, 0, 0);
        let mut h = StateHasher::new();
        emitter.hash(&mut h);
        h.finish()
    };
    assert_eq!(hash(&plain), hash(&fancy));
    let drawn = &life(&fancy, 1)[0];
    assert_eq!(drawn.look, ParticleLook3d::Streak);
    assert_eq!(drawn.blend, ParticleBlend3d::Add);
    assert_eq!(
        (drawn.stretch, drawn.glow),
        (Fx::from_int(3), Fx::from_int(4))
    );
    assert!(drawn.lit);
    assert_eq!(drawn.soft_floor, Some([Fx::ZERO, Fx::ratio(1, 2)]));
    assert_eq!(life(&plain, 1)[0].soft_floor, None);
}

#[test]
fn bounds_hold_every_particle() {
    let config = Emitter3dConfig {
        shape: EmitShape3d::Box {
            half: [s("4"), s("1"), s("2")],
        },
        size: vec![s("1")],
        cap: 900,
        ..config()
    };
    let mut cloud = life(&config, 900).remove(1);
    let (middle, half) = cloud.bounds().unwrap();
    let near = |v: Fx, to: i32| v.sub(Fx::ratio(to, 2)).abs() < Fx::ratio(1, 4);
    assert!(
        near(half.x, 9) && near(half.y, 3) && near(half.z, 5),
        "{half:?}"
    );
    assert!(cloud.origin.delta_to(middle).length() < Fx::ratio(1, 4));
    cloud.particles.clear();
    assert_eq!(cloud.bounds(), None);
}

#[test]
fn bad_looks_are_refused_by_field() {
    let bad = |change: fn(&mut Emitter3dConfig)| {
        let mut config = config();
        change(&mut config);
        config.validate().unwrap_err().to_string()
    };
    assert!(bad(|c| c.colors.clear()).contains("colors"));
    assert!(bad(|c| c.size.clear()).contains("size"));
    assert!(bad(|c| c.size[1] = s("-1")).contains("size"));
    assert!(bad(|c| c.size_jitter = s("2")).contains("size_jitter"));
    assert!(bad(|c| c.glow = s("-1")).contains("glow"));
    assert!(bad(|c| c.stretch = s("x")).contains("stretch"));
}
