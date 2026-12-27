//! Effects to start from. Each is an ordinary config: take one and change what you like.

use super::{EmitShape3d, Emitter3dConfig, Floor3d, FloorHit3d, ParticleBlend3d, ParticleLook3d};
use crate::prelude::*;
use crate::{Color, Rgba};

fn text(value: &str) -> String {
    value.to_string()
}

fn pair(least: &str, most: &str) -> [String; 2] {
    [text(least), text(most)]
}

fn upward(value: &str) -> [String; 3] {
    [text("0"), text(value), text("0")]
}

fn texts(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| text(value)).collect()
}

/// Red, green, blue and alpha at even steps over a life.
fn colors(stops: &[[u8; 4]]) -> Vec<Color> {
    let color = |&[r, g, b, a]: &[u8; 4]| Color::Rgba(Rgba::new(r, g, b, a));
    stops.iter().map(color).collect()
}

fn disc(radius: &str) -> EmitShape3d {
    EmitShape3d::Disc {
        radius: text(radius),
        inner: text("0"),
    }
}

fn ball(radius: &str) -> EmitShape3d {
    EmitShape3d::Sphere {
        radius: text(radius),
        shell: false,
    }
}

/// A sheet 12 units across, for weather. Put it above the camera, 6 to 8 units over the ground.
fn sky() -> EmitShape3d {
    EmitShape3d::Box {
        half: [text("6"), text("0.2"), text("6")],
    }
}

/// A floor at height zero that only hides where puffs sink into it.
fn soft_floor(soft: &str) -> Floor3d {
    Floor3d {
        hit: FloorHit3d::Pass,
        soft: text(soft),
        ..Floor3d::default()
    }
}

/// The effects, for a game of 60 ticks a second where a unit is about a metre.
impl Emitter3dConfig {
    /// A camp fire about a unit and a half high. [`Emitter3dConfig::embers`] go well with it.
    pub fn fire() -> Emitter3dConfig {
        Emitter3dConfig {
            spawn_rate: text("1.6"),
            lifetime: [14, 42],
            shape: disc("0.24"),
            speed: pair("0.014", "0.028"),
            spread: text("0.12"),
            gravity: upward("0.0005"),
            turbulence: text("0.001"),
            turbulence_size: text("1.6"),
            size: texts(&["0.34", "0.52", "0.38", "0.18"]),
            size_jitter: text("0.4"),
            colors: colors(&[
                [255, 205, 110, 0],
                [255, 165, 60, 150],
                [255, 100, 25, 110],
                [200, 40, 10, 0],
            ]),
            look: ParticleLook3d::Flame,
            stretch: text("16"),
            blend: ParticleBlend3d::Add,
            glow: text("1.6"),
            cap: 128,
            ..Emitter3dConfig::default()
        }
    }

    /// A few glowing specks that drift up from a fire.
    pub fn embers() -> Emitter3dConfig {
        Emitter3dConfig {
            spawn_rate: text("0.16"),
            lifetime: [50, 110],
            shape: disc("0.25"),
            speed: pair("0.016", "0.032"),
            spread: text("0.4"),
            turbulence: text("0.0012"),
            size: texts(&["0.035", "0.03", "0.01"]),
            size_jitter: text("0.5"),
            colors: colors(&[[255, 190, 90, 255], [255, 110, 30, 255], [255, 50, 10, 0]]),
            blend: ParticleBlend3d::Add,
            glow: text("4"),
            cap: 32,
            ..Emitter3dConfig::default()
        }
    }

    /// A column of smoke that takes the colour of the light.
    pub fn smoke() -> Emitter3dConfig {
        Emitter3dConfig {
            spawn_rate: text("0.4"),
            lifetime: [130, 210],
            shape: disc("0.15"),
            speed: pair("0.014", "0.024"),
            spread: text("0.2"),
            turbulence: text("0.0003"),
            turbulence_size: text("3"),
            size: texts(&["0.4", "1", "1.6", "2.2"]),
            size_jitter: text("0.3"),
            colors: colors(&[
                [120, 120, 126, 0],
                [130, 130, 136, 130],
                [150, 150, 156, 70],
                [165, 165, 170, 0],
            ]),
            spin: pair("-0.6", "0.6"),
            random_angle: true,
            look: ParticleLook3d::Puff,
            lit: true,
            cap: 128,
            ..Emitter3dConfig::default()
        }
    }

    /// A shower of sparks that bounce on a floor at height zero.
    pub fn sparks() -> Emitter3dConfig {
        Emitter3dConfig {
            spawn_rate: text("2"),
            lifetime: [30, 75],
            speed: pair("0.07", "0.15"),
            spread: text("0.55"),
            gravity: upward("-0.0045"),
            drag: text("0.985"),
            floor: Some(Floor3d {
                bounce: text("0.45"),
                ..Floor3d::default()
            }),
            size: texts(&["0.032", "0.026", "0.012"]),
            size_jitter: text("0.5"),
            colors: colors(&[[255, 240, 190, 255], [255, 170, 60, 255], [255, 80, 20, 0]]),
            look: ParticleLook3d::Streak,
            blend: ParticleBlend3d::Add,
            glow: text("4"),
            cap: 192,
            ..Emitter3dConfig::default()
        }
    }

    /// Motes that rise in a turning ring.
    pub fn magic() -> Emitter3dConfig {
        Emitter3dConfig {
            spawn_rate: text("1.5"),
            lifetime: [60, 110],
            shape: EmitShape3d::Disc {
                radius: text("0.8"),
                inner: text("0.65"),
            },
            speed: pair("0.006", "0.022"),
            turbulence: text("0.0004"),
            swirl: text("2.5"),
            size: texts(&["0.04", "0.2", "0.12", "0"]),
            size_jitter: text("0.6"),
            colors: colors(&[
                [90, 200, 255, 0],
                [110, 140, 255, 255],
                [210, 90, 255, 255],
                [255, 90, 200, 0],
            ]),
            blend: ParticleBlend3d::Add,
            glow: text("2.5"),
            cap: 192,
            ..Emitter3dConfig::default()
        }
    }

    /// Dust kicked up along the ground, soft where it meets a floor at height zero.
    pub fn dust() -> Emitter3dConfig {
        Emitter3dConfig {
            spawn_rate: text("0.5"),
            lifetime: [45, 90],
            shape: disc("0.5"),
            speed: pair("0.008", "0.03"),
            spread: text("1.2"),
            drag: text("0.95"),
            floor: Some(soft_floor("0.35")),
            inherit_velocity: text("0.3"),
            size: texts(&["0.3", "0.9", "1.3"]),
            size_jitter: text("0.4"),
            colors: colors(&[[190, 172, 144, 0], [190, 172, 144, 110], [200, 186, 162, 0]]),
            spin: pair("-1", "1"),
            random_angle: true,
            look: ParticleLook3d::Puff,
            lit: true,
            cap: 96,
            ..Emitter3dConfig::default()
        }
    }

    /// Rain over 12 by 12 units, gone at a floor at height zero.
    pub fn rain() -> Emitter3dConfig {
        Emitter3dConfig {
            spawn_rate: text("14"),
            lifetime: [60, 60],
            shape: sky(),
            speed: pair("0.24", "0.3"),
            direction: [text("0.08"), text("-1"), text("0")],
            floor: Some(Floor3d {
                hit: FloorHit3d::Die,
                ..Floor3d::default()
            }),
            size: texts(&["0.022"]),
            colors: colors(&[[185, 205, 235, 120]]),
            look: ParticleLook3d::Streak,
            stretch: text("1.8"),
            cap: 900,
            ..Emitter3dConfig::default()
        }
    }

    /// Slow snow over 12 by 12 units that settles on a floor at height zero and melts.
    pub fn snow() -> Emitter3dConfig {
        Emitter3dConfig {
            spawn_rate: text("2.4"),
            lifetime: [360, 480],
            shape: sky(),
            speed: pair("0.012", "0.026"),
            direction: upward("-1"),
            spread: text("0.3"),
            gravity: upward("-0.0004"),
            drag: text("0.98"),
            turbulence: text("0.0003"),
            turbulence_size: text("5"),
            floor: Some(Floor3d {
                bounce: text("0"),
                friction: text("1"),
                ..Floor3d::default()
            }),
            size: texts(&["0.09"]),
            size_jitter: text("0.5"),
            colors: colors(&[
                [255, 255, 255, 0],
                [255, 255, 255, 235],
                [255, 255, 255, 235],
                [255, 255, 255, 0],
            ]),
            cap: 1200,
            ..Emitter3dConfig::default()
        }
    }

    /// An explosion, as three emitters in one place: a ball of fire, sparks and the smoke left behind. They spawn
    /// nothing until [`burst`](super::Emitter3d::burst), which each takes with its own `cap`. The sparks and the smoke
    /// meet a floor at height zero.
    pub fn explosion() -> [Emitter3dConfig; 3] {
        let fire = Emitter3dConfig {
            spawn_rate: text("0"),
            lifetime: [16, 38],
            shape: ball("0.3"),
            outward: true,
            speed: pair("0", "0.13"),
            gravity: upward("0.0006"),
            drag: text("0.9"),
            size: texts(&["0.5", "1.3", "1.1", "0.4"]),
            colors: colors(&[
                [255, 240, 200, 255],
                [255, 160, 50, 190],
                [200, 55, 15, 110],
                [50, 10, 5, 0],
            ]),
            spin: pair("-2", "2"),
            random_angle: true,
            look: ParticleLook3d::Puff,
            glow: text("1.4"),
            cap: 48,
            ..Emitter3dConfig::fire()
        };
        let sparks = Emitter3dConfig {
            spawn_rate: text("0"),
            lifetime: [30, 80],
            shape: ball("0.2"),
            outward: true,
            speed: pair("0.1", "0.26"),
            drag: text("0.965"),
            cap: 128,
            ..Emitter3dConfig::sparks()
        };
        let smoke = Emitter3dConfig {
            spawn_rate: text("0"),
            lifetime: [70, 150],
            shape: ball("0.5"),
            outward: true,
            speed: pair("0.01", "0.07"),
            gravity: upward("0.0003"),
            drag: text("0.93"),
            floor: Some(soft_floor("0.6")),
            size: texts(&["0.7", "1.7", "2.3", "2.7"]),
            cap: 32,
            ..Emitter3dConfig::smoke()
        };
        [fire, sparks, smoke]
    }
}
