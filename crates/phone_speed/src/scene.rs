//! The 3D scenes: a walled court with stone blocks, props and walking figures, and how much of it each section draws.

use crate::PhoneSpeedState;
use linterna::d3::{
    DrawItem3d, Environment3d, Fog3d, Light3dKind, Mesh3dId, ModelPack, Sky3d, TileExtrusionSpec,
    Tonemap3d,
};
use linterna::prelude::*;

pub(crate) static MODELS: ModelPack = ModelPack {
    blobs: &[
        include_bytes!("../../samples/packed/models/beacon_prop.l3d"),
        include_bytes!("../../samples/packed/models/hero_actor.l3d"),
    ],
};
const PROP: Mesh3dId = Mesh3dId {
    pack: &MODELS,
    index: 0,
};
const FIGURE: Mesh3dId = Mesh3dId {
    pack: &MODELS,
    index: 1,
};

/// Cells along a side of the court, two units each.
const COURT: i32 = 20;
const FIRST_LIGHT: u32 = 1;
const COURT_ID: u32 = 20;
const FIRST_BLOCK: u32 = 1_000;
const FIRST_PROP: u32 = 5_000;
const FIRST_FIGURE: u32 = 6_000;

/// What a section draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scene {
    pub blocks: u32,
    pub props: u32,
    pub figures: u32,
    /// Lights besides the sun.
    pub lamps: u32,
    pub shadows: bool,
    /// Glow and edge smoothing.
    pub finish: bool,
    /// The share of the phone's pixels along a side, in percent.
    pub size: u32,
}

/// What most 3D games on a phone would draw.
pub const COURTYARD: Scene = Scene {
    blocks: 60,
    props: 12,
    figures: 6,
    lamps: 3,
    shadows: true,
    finish: true,
    size: 100,
};

fn color(r: u8, g: u8, b: u8) -> Color {
    Color::Rgba(Rgba::rgb(r, g, b))
}

/// A place in the court for thing `n`, spread out evenly and the same every time.
fn place(n: u32, y: Fx) -> WorldPos3 {
    let n = n as i32;
    let spread = |step: i32| Fx::ratio((n * step + 37) % 340 - 170, 10);
    WorldPos3::from_units(spread(97), y, spread(61))
}

pub(crate) fn draw(state: &PhoneSpeedState, scene: Scene, out: &mut DrawList3d) {
    let turn = Angle::from_bits(state.tick.wrapping_mul(u32::MAX / 2_400));
    let around = QuatFx::from_axis_angle(Vec3Fx::Y, turn);
    out.set_camera(Camera3d {
        eye: WorldPos3::ORIGIN.offset(around.rotate(Vec3Fx::new(
            Fx::ZERO,
            Fx::from_int(7),
            Fx::from_int(15),
        ))),
        orientation: QuatFx::from_yaw_pitch_roll(turn, Angle::from_degrees(-22), Angle::ZERO),
        projection: Projection3d::Perspective {
            fov_y: Angle::from_degrees(60),
            near: Fx::ratio(1, 5),
            far: Fx::from_int(100),
        },
        viewport: Viewport::FULL,
    });
    out.set_environment(Environment3d {
        sky: Sky3d::Gradient {
            zenith: color(46, 68, 124),
            horizon: color(236, 158, 106),
            nadir: color(108, 100, 114),
        },
        ambient_intensity: Fx::ratio(13, 20),
        fog: Some(Fog3d {
            color: color(212, 152, 114),
            density: Fx::ratio(1, 140),
            start_dist: Fx::from_int(18),
            height_falloff: Fx::ratio(1, 20),
        }),
        tonemap: match scene.finish {
            true => Tonemap3d::Aces,
            false => Tonemap3d::None,
        },
    });
    lights(scene, out);
    out.push(
        COURT_ID,
        DrawItem3d::TileExtrusion {
            spec: court(),
            cast_shadows: scene.shadows,
        },
    );
    let spin = QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees(state.tick as i32));
    for n in 0..scene.blocks {
        let half = Fx::ratio(n as i32 % 5 + 4, 10);
        out.push(
            FIRST_BLOCK + n,
            DrawItem3d::Primitive {
                pose: Pose3d {
                    pos: place(n, half),
                    rot: if n % 4 == 0 { spin } else { QuatFx::IDENTITY },
                },
                scale: Vec3Fx::splat(half.add_sat(half)),
                shape: match n % 3 {
                    0 => Primitive3d::Box,
                    1 => Primitive3d::Sphere,
                    _ => Primitive3d::Cylinder,
                },
                material: Material3d {
                    metallic: (n % 4 * 60) as u8,
                    roughness: 90 + (n % 5 * 30) as u8,
                    emissive: if n % 10 == 0 {
                        Rgba::rgb(255, 120, 40)
                    } else {
                        Rgba::rgb(0, 0, 0)
                    },
                    ..Material3d::pbr(color(150 + (n % 7 * 12) as u8, 140, 120))
                },
                cast_shadows: scene.shadows,
            },
        );
    }
    for n in 0..scene.props {
        out.push(
            FIRST_PROP + n,
            DrawItem3d::Mesh {
                pose: Pose3d {
                    pos: place(n * 7 + 3, Fx::ZERO),
                    rot: QuatFx::IDENTITY,
                },
                scale: Vec3Fx::ONE,
                mesh: PROP,
                submesh: None,
                material_override: None,
                cast_shadows: scene.shadows,
            },
        );
    }
    for n in 0..scene.figures {
        let root = Pose3d {
            pos: place(n * 11 + 5, Fx::ZERO),
            rot: QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees(n as i32 * 50)),
        };
        let id = FIRST_FIGURE + n;
        let (walker, rig) = (&state.walker, &state.rig);
        walker.draw(id, root, Vec3Fx::ONE, FIGURE, rig, out);
    }
}

fn lights(scene: Scene, out: &mut DrawList3d) {
    let mut light = |id, kind, color, intensity, shadows| {
        let intensity = Fx::from_int(intensity);
        out.push(
            id,
            DrawItem3d::Light {
                kind,
                color,
                intensity,
                shadows,
            },
        );
    };
    let direction = Vec3Fx::new(Fx::ratio(-1, 2), Fx::from_int(-1), Fx::ratio(-1, 2));
    let sun = Light3dKind::Directional { direction };
    light(FIRST_LIGHT, sun, color(255, 224, 186), 3, scene.shadows);
    for n in 0..scene.lamps {
        let lamp = Light3dKind::Point {
            pos: place(n * 5 + 2, Fx::from_int(3)),
            range: Fx::from_int(12),
        };
        let color = color(98 + n as u8 * 20, 212, 228 - n as u8 * 20);
        light(FIRST_LIGHT + 1 + n, lamp, color, 3, false);
    }
}

/// The floor, the walls around it and a few pillars.
fn court() -> TileExtrusionSpec {
    let cell = |n: i32| {
        let (c, r) = (n % COURT, n / COURT);
        let edge = c == 0 || r == 0 || c == COURT - 1 || r == COURT - 1;
        let pillar = c % 6 == 3 && r % 6 == 3;
        match (edge, pillar) {
            (true, _) => 5,
            (_, true) => 4,
            _ => 1,
        }
    };
    let heights: Vec<u16> = (0..COURT * COURT).map(cell).collect();
    TileExtrusionSpec {
        revision: 1,
        origin: WorldPos3::from_units(
            Fx::from_int(-COURT),
            // The floor is one step high, so its top is at zero.
            Fx::from_int(-1),
            Fx::from_int(-COURT),
        ),
        cols: COURT as u16,
        rows: COURT as u16,
        cell_size: Fx::from_int(2),
        step_height: Fx::ONE,
        cell_materials: heights.iter().map(|&h| u16::from(h > 1)).collect(),
        heights,
        materials: vec![
            Material3d::pbr(color(152, 156, 166)),
            Material3d::pbr(color(192, 168, 134)),
        ],
    }
}
