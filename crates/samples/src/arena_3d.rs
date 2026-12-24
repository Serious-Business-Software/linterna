//! Golden-hour 3D proving ground: FPS `LockedLook`, `TileExtrusion` cover courtyard, and glowing bolts.

use linterna::d3::{
    Environment3d, Fog3d, Light3dKind, Shading3d, Sky3d, TileExtrusionSpec, Tonemap3d,
};
use linterna::game::mouse_buttons;
use linterna::prelude::*;
use serde::{Deserialize, Serialize};

const ARENA: usize = 12;

fn arena_heights() -> Vec<u16> {
    let mut h = vec![1u16; ARENA * ARENA];
    for r in 0..ARENA {
        for c in 0..ARENA {
            if r == 0 || c == 0 || r + 1 == ARENA || c + 1 == ARENA {
                h[r * ARENA + c] = 4;
            } else if matches!((c, r), (3, 3) | (8, 3) | (3, 8) | (8, 8)) {
                h[r * ARENA + c] = 3;
            } else {
                h[r * ARENA + c] = 0;
            }
        }
    }
    h
}

#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Arena3dConfig {
    pub move_speed_q16: i32,
    #[cfg(feature = "d3")]
    pub scene: linterna::scene3d::Scene3dDoc,
}

impl Default for Arena3dConfig {
    fn default() -> Self {
        serde_json::from_str(include_str!("../arena_3d.json")).expect("valid arena_3d.json")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Target3d {
    pub x_q16: i32,
    pub y_q16: i32,
    pub z_q16: i32,
    pub dir: i8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bolt3d {
    pub pos_q16: [i32; 3],
    pub vel_q16: [i32; 3],
    pub life: u8,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Arena3dState {
    pub pos_q16: [i32; 3],
    pub yaw_bits: u32,
    pub pitch_bits: i32,
    pub look: LookTracker,
    pub targets: [Target3d; 3],
    pub bolts: Vec<Bolt3d>,
    pub prev_fire: bool,
    pub cooldown: u8,
    pub score: u32,
    pub hits: u32,
    pub tick: u32,
    pub speed_q16: i32,
    #[serde(with = "linterna::game::serde_pos3")]
    pub door_blocker: WorldPos3,
    #[cfg(feature = "d3")]
    #[serde(skip)]
    pub scene: linterna::scene3d::Scene3d,
}

pub struct Arena3d;

fn eye_camera(state: &Arena3dState) -> Camera3d {
    Camera3d {
        eye: WorldPos3::from_units(
            Fx(state.pos_q16[0]),
            Fx(state.pos_q16[1]),
            Fx(state.pos_q16[2]),
        ),
        orientation: QuatFx::from_yaw_pitch_roll(
            Angle::from_bits(state.yaw_bits),
            Angle::from_bits(state.pitch_bits as u32),
            Angle::ZERO,
        ),
        projection: Projection3d::Perspective {
            fov_y: Angle::from_degrees(68),
            near: Fx::ratio(1, 5),
            far: Fx::from_int(100),
        },
        viewport: Viewport::FULL,
    }
}

fn spawn_target(ctx: &TickCtx, idx: u32) -> Target3d {
    let col = (ctx.rand(1, idx) % 8) as i32 + 2;
    let row = (ctx.rand(2, idx) % 4) as i32 + 2;
    Target3d {
        x_q16: Fx::from_int(col * 2 + 1).raw(),
        y_q16: Fx::from_int(3).raw(),
        z_q16: Fx::from_int(row * 2 + 1).raw(),
        dir: if ctx.rand(3, idx).is_multiple_of(2) {
            1
        } else {
            -1
        },
    }
}

impl Game for Arena3d {
    type Config = Arena3dConfig;
    type State = Arena3dState;
    const NAME: &'static str = "arena_3d";
    const TICK_RATE: u32 = 60;

    fn init(config: &Self::Config, _seed: u32) -> Result<Self::State, ConfigError> {
        #[cfg(feature = "d3")]
        let (scene, door_blocker) = {
            let mut scene = linterna::scene3d::Scene3d::from_doc(
                &config.scene,
                linterna::game::ContentSet::empty_ref(),
            )
            .map_err(|e| ConfigError::Invalid {
                field: "scene".into(),
                problem: e.to_string(),
            })?;
            let beacon =
                linterna::assets3d::model::ModelAsset3d::decode_l3d(crate::models::MODELS.blobs[0])
                    .map_err(|e| ConfigError::Invalid {
                        field: "models".into(),
                        problem: e.to_string(),
                    })?;
            scene.bind_named_models(&[("beacon_prop", &beacon)]);
            if let Some(beacon_id) = scene.node_by_name("beacon_prop")
                && let Some(sock_id) = scene.socket_node(beacon_id, "prop_top")
                && let Some(orb_id) = scene.node_by_name("beacon_orb")
            {
                let _ = scene.reparent(orb_id, Some(sock_id));
            }
            let door_blocker = scene
                .node_by_name("door_blocker")
                .and_then(|id| scene.world_pose(id))
                .map(|(p, _, _)| p)
                .ok_or_else(|| ConfigError::Invalid {
                    field: "scene".into(),
                    problem: "missing door_blocker node".into(),
                })?;
            (scene, door_blocker)
        };
        #[cfg(not(feature = "d3"))]
        let door_blocker =
            WorldPos3::from_units(Fx::from_int(12), Fx::from_int(6), Fx::from_int(10));
        Ok(Arena3dState {
            pos_q16: [
                Fx::from_int(12).raw(),
                Fx::from_int(2).raw(),
                Fx::from_int(18).raw(),
            ],
            yaw_bits: 0,
            pitch_bits: 0,
            look: LookTracker::default(),
            targets: [
                Target3d {
                    x_q16: Fx::from_int(6).raw(),
                    y_q16: Fx::from_int(3).raw(),
                    z_q16: Fx::from_int(6).raw(),
                    dir: 1,
                },
                Target3d {
                    x_q16: Fx::from_int(12).raw(),
                    y_q16: Fx::from_int(3).raw(),
                    z_q16: Fx::from_int(8).raw(),
                    dir: -1,
                },
                Target3d {
                    x_q16: Fx::from_int(18).raw(),
                    y_q16: Fx::from_int(3).raw(),
                    z_q16: Fx::from_int(6).raw(),
                    dir: 1,
                },
            ],
            bolts: Vec::new(),
            prev_fire: false,
            cooldown: 0,
            score: 0,
            hits: 0,
            tick: 0,
            speed_q16: config.move_speed_q16.clamp(2_048, 32_768),
            door_blocker,
            #[cfg(feature = "d3")]
            scene,
        })
    }

    fn pointer_3d(_state: &Self::State) -> Option<PointerMode3d> {
        Some(PointerMode3d::LockedLook)
    }

    fn tick(state: &mut Self::State, inputs: &Inputs, ctx: &mut TickCtx) {
        state.tick += 1;
        let [dyaw, dpitch] = state
            .look
            .step(inputs, 0, Angle::from_degrees(150), Self::TICK_RATE);
        state.yaw_bits = (i64::from(state.yaw_bits) + dyaw) as u32;
        let max_pitch = i64::from(Angle::from_degrees(65).bits() as i32);
        state.pitch_bits =
            (i64::from(state.pitch_bits) + dpitch).clamp(-max_pitch, max_pitch) as i32;

        let p = inputs.players[0];
        let yaw_rot = QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_bits(state.yaw_bits));
        let fwd = yaw_rot.rotate(Vec3Fx::NEG_Z);
        let right = yaw_rot.rotate(Vec3Fx::X);
        let speed = Fx(state.speed_q16);
        let move_x = Fx::from_int(i32::from(p.axis[0].signum())).mul_sat(speed);
        let move_z = Fx::from_int(i32::from(p.axis[1].signum())).mul_sat(speed);
        let nx = state.pos_q16[0] + right.x.mul_sat(move_x).raw() + fwd.x.mul_sat(move_z).raw();
        let nz = state.pos_q16[2] + right.z.mul_sat(move_x).raw() + fwd.z.mul_sat(move_z).raw();
        let min_b = Fx::ratio(5, 2).raw();
        let max_b = Fx::ratio(43, 2).raw();
        state.pos_q16[0] = nx.clamp(min_b, max_b);
        state.pos_q16[2] = nz.clamp(min_b, max_b);
        state.pos_q16[1] = Fx::from_int(2).raw();

        let fire_down = (p.buttons & buttons::ACTION) != 0
            || inputs
                .mouse
                .is_some_and(|m| (m.buttons & mouse_buttons::LEFT) != 0);
        let fire_edge = fire_down && !state.prev_fire;
        state.prev_fire = fire_down;
        if state.cooldown > 0 {
            state.cooldown -= 1;
        }
        if fire_edge && state.cooldown == 0 && state.bolts.len() < 6 {
            let dir = eye_camera(state).orientation.rotate(Vec3Fx::NEG_Z);
            let muzzle = Fx::ratio(3, 2);
            let bvel = Fx::ratio(3, 5);
            state.bolts.push(Bolt3d {
                pos_q16: [
                    state.pos_q16[0] + dir.x.mul_sat(muzzle).raw(),
                    state.pos_q16[1] + dir.y.mul_sat(muzzle).raw(),
                    state.pos_q16[2] + dir.z.mul_sat(muzzle).raw(),
                ],
                vel_q16: [
                    dir.x.mul_sat(bvel).raw(),
                    dir.y.mul_sat(bvel).raw(),
                    dir.z.mul_sat(bvel).raw(),
                ],
                life: 45,
            });
            state.cooldown = 8;
        }

        for t in &mut state.targets {
            t.x_q16 += i32::from(t.dir) * 2_048;
            if t.x_q16 < Fx::from_int(4).raw() || t.x_q16 > Fx::from_int(20).raw() {
                t.dir = -t.dir;
            }
        }

        let mut kept = Vec::with_capacity(state.bolts.len());
        let hit_r = Fx::ratio(5, 4).raw();
        for mut b in state.bolts.drain(..) {
            if b.life == 0 {
                continue;
            }
            b.life -= 1;
            for i in 0..3 {
                b.pos_q16[i] += b.vel_q16[i];
            }
            let mut hit = None;
            for (ti, t) in state.targets.iter().enumerate() {
                let dx = (b.pos_q16[0] - t.x_q16).abs();
                let dy = (b.pos_q16[1] - t.y_q16).abs();
                let dz = (b.pos_q16[2] - t.z_q16).abs();
                if dx < hit_r && dy < hit_r && dz < hit_r {
                    hit = Some(ti);
                    break;
                }
            }
            if let Some(ti) = hit {
                state.score += 100;
                state.hits += 1;
                state.targets[ti] = spawn_target(ctx, state.hits + ti as u32);
            } else {
                kept.push(b);
            }
        }
        state.bolts = kept;
    }

    fn hash(state: &Self::State, h: &mut StateHasher) {
        for v in state.pos_q16 {
            h.write_i32(v);
        }
        h.write_u32(state.yaw_bits);
        h.write_i32(state.pitch_bits);
        state.look.hash_into(h);
        for t in state.targets {
            h.write_i32(t.x_q16);
            h.write_i32(t.y_q16);
            h.write_i32(t.z_q16);
            h.write_i32(i32::from(t.dir));
        }
        h.write_u32(state.bolts.len() as u32);
        h.write_u32(state.score);
        h.write_u32(state.hits);
        for c in state.door_blocker.chunk {
            h.write_i32(c);
        }
        for l in state.door_blocker.local {
            h.write_fx(l);
        }
    }

    fn spatial_3d(state: &Self::State, out: &mut linterna::d3::SpatialWorld3d) {
        #[cfg(feature = "d3")]
        state.scene.describe_spatial(out);
        #[cfg(not(feature = "d3"))]
        let _ = (state, out);
    }

    fn draw_3d(state: &Self::State, out: &mut DrawList3d) {
        out.set_camera(eye_camera(state));
        out.set_environment(Environment3d {
            sky: Sky3d::Gradient {
                zenith: Color::Rgba(Rgba::new(46, 68, 124, 255)),
                horizon: Color::Rgba(Rgba::new(236, 158, 106, 255)),
                nadir: Color::Rgba(Rgba::new(108, 100, 114, 255)),
            },
            ambient_intensity: Fx::ratio(13, 20),
            fog: Some(Fog3d {
                color: Color::Rgba(Rgba::new(212, 152, 114, 255)),
                density: Fx::ratio(1, 140),
                start_dist: Fx::from_int(18),
                height_falloff: Fx::ratio(1, 20),
            }),
            tonemap: Tonemap3d::Aces,
        });
        #[cfg(feature = "d3")]
        state.scene.draw_models(out, |id| {
            (id == "beacon_prop").then_some(crate::models::BEACON_PROP)
        });
        out.push(
            1_001,
            DrawItem3d::Light {
                kind: Light3dKind::Directional {
                    direction: Vec3Fx::new(Fx::ratio(-1, 2), Fx::from_int(-1), Fx::ratio(-1, 2)),
                },
                color: Color::Rgba(Rgba::new(255, 224, 186, 255)),
                intensity: Fx::from_int(3),
                shadows: true,
            },
        );
        out.push(
            1_002,
            DrawItem3d::Light {
                kind: Light3dKind::Point {
                    pos: WorldPos3::from_units(Fx::from_int(12), Fx::from_int(5), Fx::from_int(12)),
                    range: Fx::from_int(14),
                },
                color: Color::Rgba(Rgba::new(98, 212, 228, 255)),
                intensity: Fx::from_int(3),
                shadows: false,
            },
        );
        let heights = arena_heights();
        let mats = vec![
            Material3d::pbr(Color::Rgba(Rgba::new(152, 156, 166, 255))),
            Material3d::pbr(Color::Rgba(Rgba::new(192, 168, 134, 255))),
            Material3d {
                metallic: 64,
                roughness: 160,
                ..Material3d::pbr(Color::Rgba(Rgba::new(142, 150, 168, 255)))
            },
        ];
        let cell_materials = heights
            .iter()
            .map(|&h| match h {
                1 => 0,
                2 => 1,
                _ => 2,
            })
            .collect();
        out.push(
            1_003,
            DrawItem3d::TileExtrusion {
                spec: TileExtrusionSpec {
                    revision: 1,
                    origin: WorldPos3::default(),
                    cols: ARENA as u16,
                    rows: ARENA as u16,
                    cell_size: Fx::from_int(2),
                    step_height: Fx::ONE,
                    heights,
                    materials: mats,
                    cell_materials,
                },
                cast_shadows: true,
            },
        );
        let spin = QuatFx::from_axis_angle(Vec3Fx::Y, Angle::from_degrees((state.tick * 3) as i32));
        for (i, t) in state.targets.iter().enumerate() {
            out.push(
                1_020 + i as u32,
                DrawItem3d::Primitive {
                    pose: Pose3d {
                        pos: WorldPos3::from_units(Fx(t.x_q16), Fx(t.y_q16), Fx(t.z_q16)),
                        rot: spin,
                    },
                    scale: Vec3Fx::splat(Fx::ratio(6, 5)),
                    shape: Primitive3d::Box,
                    material: Material3d {
                        shading: Shading3d::Toon,
                        emissive: Rgba::new(220, 96, 48, 255),
                        emissive_strength: Fx::ratio(1, 3),
                        ..Material3d::pbr(Color::Rgba(Rgba::new(230, 114, 62, 255)))
                    },
                    cast_shadows: true,
                },
            );
        }
        for (i, b) in state.bolts.iter().enumerate() {
            out.push(
                1_050 + i as u32,
                DrawItem3d::Primitive {
                    pose: Pose3d {
                        pos: WorldPos3::from_units(
                            Fx(b.pos_q16[0]),
                            Fx(b.pos_q16[1]),
                            Fx(b.pos_q16[2]),
                        ),
                        rot: QuatFx::IDENTITY,
                    },
                    scale: Vec3Fx::splat(Fx::ratio(1, 3)),
                    shape: Primitive3d::Sphere,
                    material: Material3d {
                        shading: Shading3d::Unlit,
                        emissive: Rgba::new(112, 238, 248, 255),
                        emissive_strength: Fx::from_int(2),
                        ..Material3d::pbr(Color::Rgba(Rgba::new(140, 246, 255, 255)))
                    },
                    cast_shadows: false,
                },
            );
        }
    }

    fn draw(state: &Self::State, out: &mut DrawList) {
        out.push_in(
            Space::Screen,
            100,
            false,
            DrawItem::Rect {
                center: WorldPos::from_units(Fx::from_int(640), Fx::from_int(360)),
                half: Vec2Fx::new(Fx::from_int(9), Fx::from_int(2)),
                color: Color::Rgba(Rgba::new(244, 238, 224, 220)),
            },
        );
        out.push_in(
            Space::Screen,
            101,
            false,
            DrawItem::Rect {
                center: WorldPos::from_units(Fx::from_int(640), Fx::from_int(360)),
                half: Vec2Fx::new(Fx::from_int(2), Fx::from_int(9)),
                color: Color::Rgba(Rgba::new(244, 238, 224, 220)),
            },
        );
        out.push_in(
            Space::Screen,
            102,
            false,
            DrawItem::Rect {
                center: WorldPos::from_units(Fx::from_int(176), Fx::from_int(38)),
                half: Vec2Fx::new(Fx::from_int(160), Fx::from_int(24)),
                color: Color::Rgba(Rgba::new(20, 24, 36, 195)),
            },
        );
        out.push_in(
            Space::Screen,
            103,
            false,
            DrawItem::Text {
                pos: WorldPos::from_units(Fx::from_int(26), Fx::from_int(24)),
                text: format!("ARENA 3D  HITS {}  SCORE {}", state.hits, state.score),
                font: FontId::DEFAULT,
                px: 20,
                color: Color::Rgba(Rgba::new(244, 238, 224, 255)),
                align: Default::default(),
                max_width: None,
                layer: 2,
            },
        );
    }
}
