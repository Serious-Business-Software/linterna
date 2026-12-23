//! Terraced 2.5D citadel tactics: stepped `TileExtrusion` board, directional shadows, and `Billboard` units.

use crate::sprites::{DODGE_CHASER, HERO};
use linterna::d3::{
    AlphaMode3d, BillboardMode, Environment3d, Fog3d, Light3dKind, Sky3d, TileExtrusionSpec,
    Tonemap3d,
};
use linterna::game::mouse_buttons;
use linterna::prelude::*;
use serde::{Deserialize, Serialize};

const BOARD: usize = 8;

#[rustfmt::skip]
const HEIGHTS: [u16; BOARD * BOARD] = [
    3, 3, 2, 2, 2, 1, 1, 1,
    3, 4, 2, 2, 2, 2, 1, 1,
    2, 2, 2, 3, 2, 2, 2, 1,
    2, 2, 3, 3, 2, 2, 2, 2,
    2, 2, 2, 2, 3, 3, 2, 2,
    1, 2, 2, 2, 3, 2, 2, 2,
    1, 1, 2, 2, 2, 2, 4, 3,
    1, 1, 1, 2, 2, 2, 3, 3,
];

#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Tactics25dConfig {
    pub unit_hp: u8,
}

impl Default for Tactics25dConfig {
    fn default() -> Self {
        Self { unit_hp: 3 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unit25d {
    pub col: u8,
    pub row: u8,
    pub hp: u8,
    pub team: u8,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tactics25dState {
    pub units: [Unit25d; 4],
    pub selected: usize,
    pub cursor: [u8; 2],
    pub prev_buttons: u16,
    pub prev_mouse_buttons: u8,
    pub last_mouse: Option<[i32; 4]>,
    pub move_cooldown: u8,
    pub turn: u32,
    pub score: u32,
    pub won: Option<u8>,
}

pub struct Tactics25d;

fn board_materials() -> Vec<Material3d> {
    vec![
        Material3d::pbr(Color::Rgba(Rgba::new(196, 184, 158, 255))),
        Material3d::pbr(Color::Rgba(Rgba::new(112, 134, 96, 255))),
        Material3d::pbr(Color::Rgba(Rgba::new(178, 138, 102, 255))),
        Material3d {
            metallic: 36,
            roughness: 175,
            ..Material3d::pbr(Color::Rgba(Rgba::new(98, 108, 122, 255)))
        },
    ]
}

fn tile_height(col: u8, row: u8) -> Fx {
    let h = HEIGHTS[row as usize * BOARD + col as usize];
    Fx::from_int(i32::from(h)) * Fx::ratio(3, 4)
}

fn cell_center(col: u8, row: u8, y_offset: Fx) -> WorldPos3 {
    WorldPos3::from_units(
        Fx::from_int(i32::from(col) * 2 + 1),
        tile_height(col, row) + y_offset,
        Fx::from_int(i32::from(row) * 2 + 1),
    )
}

fn camera() -> Camera3d {
    Camera3d::look_at(
        WorldPos3::from_units(Fx::from_int(15), Fx::from_int(13), Fx::from_int(18)),
        WorldPos3::from_units(Fx::from_int(7), Fx::from_int(1), Fx::from_int(7)),
        Vec3Fx::Y,
        Projection3d::Perspective {
            fov_y: Angle::from_degrees(48),
            near: Fx::ratio(1, 2),
            far: Fx::from_int(90),
        },
    )
}

fn manhattan(a: [u8; 2], b: [u8; 2]) -> u8 {
    a[0].abs_diff(b[0]) + a[1].abs_diff(b[1])
}

fn occupant(units: &[Unit25d; 4], pos: [u8; 2]) -> Option<usize> {
    units.iter().position(|u| u.hp > 0 && [u.col, u.row] == pos)
}

fn run_enemy_turn(state: &mut Tactics25dState) {
    for ei in 2..4 {
        if state.units[ei].hp == 0 {
            continue;
        }
        let epos = [state.units[ei].col, state.units[ei].row];
        let Some(target) = (0..2)
            .filter(|&pi| state.units[pi].hp > 0)
            .min_by_key(|&pi| manhattan(epos, [state.units[pi].col, state.units[pi].row]))
        else {
            state.won = Some(1);
            return;
        };
        let tpos = [state.units[target].col, state.units[target].row];
        if manhattan(epos, tpos) == 1 {
            state.units[target].hp = state.units[target].hp.saturating_sub(1);
        } else {
            let mut next = epos;
            if tpos[0] != epos[0] {
                next[0] = if tpos[0] > epos[0] {
                    epos[0] + 1
                } else {
                    epos[0] - 1
                };
            } else if tpos[1] != epos[1] {
                next[1] = if tpos[1] > epos[1] {
                    epos[1] + 1
                } else {
                    epos[1] - 1
                };
            }
            if occupant(&state.units, next).is_none() {
                (state.units[ei].col, state.units[ei].row) = (next[0], next[1]);
            }
        }
    }
    if (0..2).all(|i| state.units[i].hp == 0) {
        state.won = Some(1);
    }
}

impl Game for Tactics25d {
    type Config = Tactics25dConfig;
    type State = Tactics25dState;
    const NAME: &'static str = "tactics_25d";
    const TICK_RATE: u32 = 60;

    fn init(config: &Self::Config, _seed: u32) -> Result<Self::State, ConfigError> {
        let hp = config.unit_hp.max(1);
        Ok(Tactics25dState {
            units: [
                Unit25d {
                    col: 1,
                    row: 6,
                    hp,
                    team: 0,
                },
                Unit25d {
                    col: 2,
                    row: 5,
                    hp,
                    team: 0,
                },
                Unit25d {
                    col: 6,
                    row: 1,
                    hp,
                    team: 1,
                },
                Unit25d {
                    col: 5,
                    row: 2,
                    hp,
                    team: 1,
                },
            ],
            selected: 0,
            cursor: [2, 5],
            prev_buttons: 0,
            prev_mouse_buttons: 0,
            last_mouse: None,
            move_cooldown: 0,
            turn: 1,
            score: 0,
            won: None,
        })
    }

    fn pointer_3d(_state: &Self::State) -> Option<PointerMode3d> {
        Some(PointerMode3d::ViewPlane {
            viewport: Viewport::FULL,
        })
    }

    fn tick(state: &mut Self::State, inputs: &Inputs, _ctx: &mut TickCtx) {
        let p = inputs.players[0];
        let action_edge =
            (p.buttons & buttons::ACTION) != 0 && (state.prev_buttons & buttons::ACTION) == 0;
        let mouse_edge = inputs
            .mouse
            .is_some_and(|m| (m.buttons & mouse_buttons::LEFT) != 0)
            && (state.prev_mouse_buttons & mouse_buttons::LEFT) == 0;
        state.prev_buttons = p.buttons;
        state.prev_mouse_buttons = inputs.mouse.map_or(0, |m| m.buttons);

        if state.won.is_some() {
            if action_edge {
                *state = Self::init(&Tactics25dConfig::default(), 0).expect("reset");
            }
            return;
        }

        let mouse_pos = inputs.mouse.map(|m| {
            [
                m.pos.chunk[0],
                m.pos.chunk[1],
                m.pos.local[0].0,
                m.pos.local[1].0,
            ]
        });
        let mouse_moved = mouse_pos != state.last_mouse;
        state.last_mouse = mouse_pos;
        if let Some(m) = inputs.mouse
            && (mouse_moved || mouse_edge)
            && let Some((origin, ray)) = camera().view_plane_ray(m.pos, Fx::from_int(80))
            && ray.dir_q30[1] < -(1 << 22)
        {
            let origin_off = WorldPos3::default().delta_to(origin);
            let plane_y = Fx::ratio(3, 2);
            let num = i128::from(origin_off.y.raw() - plane_y.raw()) << 30;
            let t_q16 = (num / i128::from(-ray.dir_q30[1])).clamp(0, i128::from(i32::MAX));
            let hx = origin_off.x + Fx(((t_q16 * i128::from(ray.dir_q30[0])) >> 30) as i32);
            let hz = origin_off.z + Fx(((t_q16 * i128::from(ray.dir_q30[2])) >> 30) as i32);
            let col = (hx.raw() / Fx::from_int(2).raw()).clamp(0, (BOARD - 1) as i32) as u8;
            let row = (hz.raw() / Fx::from_int(2).raw()).clamp(0, (BOARD - 1) as i32) as u8;
            state.cursor = [col, row];
        }

        if state.move_cooldown > 0 {
            state.move_cooldown -= 1;
        } else if p.axis[0] != 0 || p.axis[1] != 0 {
            let nx = (i16::from(state.cursor[0]) + i16::from(p.axis[0].signum()))
                .clamp(0, (BOARD - 1) as i16) as u8;
            let nz = (i16::from(state.cursor[1]) - i16::from(p.axis[1].signum()))
                .clamp(0, (BOARD - 1) as i16) as u8;
            state.cursor = [nx, nz];
            state.move_cooldown = 10;
        }

        if !(action_edge || mouse_edge) {
            return;
        }
        if let Some(idx) = occupant(&state.units, state.cursor) {
            if state.units[idx].team == 0 {
                state.selected = idx;
                return;
            }
            let sel = state.units[state.selected];
            if sel.hp > 0 && manhattan([sel.col, sel.row], state.cursor) <= 3 {
                state.units[idx].hp = state.units[idx].hp.saturating_sub(1);
                state.score += if state.units[idx].hp == 0 { 100 } else { 40 };
                state.turn += 1;
                if (2..4).all(|i| state.units[i].hp == 0) {
                    state.won = Some(0);
                } else {
                    run_enemy_turn(state);
                }
            }
            return;
        }
        let sel = state.units[state.selected];
        if sel.hp > 0 && manhattan([sel.col, sel.row], state.cursor) <= 3 {
            (
                state.units[state.selected].col,
                state.units[state.selected].row,
            ) = (state.cursor[0], state.cursor[1]);
            state.turn += 1;
            run_enemy_turn(state);
        }
    }

    fn hash(state: &Self::State, h: &mut StateHasher) {
        for u in state.units {
            h.write_u32(
                u32::from(u.col)
                    | (u32::from(u.row) << 8)
                    | (u32::from(u.hp) << 16)
                    | (u32::from(u.team) << 24),
            );
        }
        h.write_u32(state.selected as u32);
        h.write_u32(u32::from(state.cursor[0]) | (u32::from(state.cursor[1]) << 8));
        h.write_u32(state.turn);
        h.write_u32(state.score);
        h.write_u32(state.won.map_or(0, |w| u32::from(w) + 1));
        if let Some(lp) = state.last_mouse {
            h.write_u32(1);
            for v in lp {
                h.write_i32(v);
            }
        } else {
            h.write_u32(0);
        }
    }

    fn draw_3d(state: &Self::State, out: &mut DrawList3d) {
        out.set_camera(camera());
        out.set_environment(Environment3d {
            sky: Sky3d::Gradient {
                zenith: Color::Rgba(Rgba::new(58, 96, 152, 255)),
                horizon: Color::Rgba(Rgba::new(186, 206, 224, 255)),
                nadir: Color::Rgba(Rgba::new(64, 58, 52, 255)),
            },
            ambient_intensity: Fx::ratio(2, 5),
            fog: Some(Fog3d {
                color: Color::Rgba(Rgba::new(178, 198, 214, 255)),
                density: Fx::ratio(1, 140),
                start_dist: Fx::from_int(18),
                height_falloff: Fx::ratio(1, 20),
            }),
            tonemap: Tonemap3d::Agx,
        });
        out.push(
            1,
            DrawItem3d::Light {
                kind: Light3dKind::Directional {
                    direction: Vec3Fx::new(Fx::ratio(-3, 5), Fx::from_int(-1), Fx::ratio(-2, 5)),
                },
                color: Color::Rgba(Rgba::new(255, 244, 224, 255)),
                intensity: Fx::from_int(3),
                shadows: true,
            },
        );
        let cell_materials = HEIGHTS
            .iter()
            .map(|&h| match h {
                1 => 1,
                2 => 0,
                3 => 2,
                _ => 3,
            })
            .collect();
        out.push(
            2,
            DrawItem3d::TileExtrusion {
                spec: TileExtrusionSpec {
                    revision: 1,
                    origin: WorldPos3::default(),
                    cols: BOARD as u16,
                    rows: BOARD as u16,
                    cell_size: Fx::from_int(2),
                    step_height: Fx::ratio(3, 4),
                    heights: HEIGHTS.to_vec(),
                    materials: board_materials(),
                    cell_materials,
                },
                cast_shadows: true,
            },
        );
        out.push(
            3,
            DrawItem3d::Primitive {
                pose: Pose3d {
                    pos: cell_center(state.cursor[0], state.cursor[1], Fx::ratio(1, 20)),
                    rot: QuatFx::IDENTITY,
                },
                scale: Vec3Fx::new(Fx::ratio(9, 5), Fx::ratio(1, 10), Fx::ratio(9, 5)),
                shape: Primitive3d::Plane,
                material: Material3d {
                    alpha_mode: AlphaMode3d::Blend,
                    ..Material3d::pbr(Color::Rgba(Rgba::new(82, 208, 232, 160)))
                },
                cast_shadows: false,
            },
        );
        for (i, u) in state.units.iter().enumerate() {
            if u.hp == 0 {
                continue;
            }
            if i == state.selected {
                out.push(
                    10,
                    DrawItem3d::Primitive {
                        pose: Pose3d {
                            pos: cell_center(u.col, u.row, Fx::ratio(1, 16)),
                            rot: QuatFx::IDENTITY,
                        },
                        scale: Vec3Fx::new(Fx::ratio(3, 2), Fx::ratio(1, 10), Fx::ratio(3, 2)),
                        shape: Primitive3d::Cylinder,
                        material: Material3d::pbr(Color::Rgba(Rgba::new(238, 198, 72, 255))),
                        cast_shadows: false,
                    },
                );
            }
            out.push(
                20 + i as u32,
                DrawItem3d::Billboard {
                    pos: cell_center(u.col, u.row, Fx::from_int(1)),
                    size: Vec2Fx::new(Fx::ratio(7, 4), Fx::ratio(7, 4)),
                    mode: BillboardMode::CylindricalY,
                    sprite: if u.team == 0 { HERO } else { DODGE_CHASER },
                    frame: (state.turn as u16) % 2,
                    tint: if u.team == 0 {
                        Color::White
                    } else {
                        Color::Rgba(Rgba::new(255, 190, 140, 255))
                    },
                    alpha_mode: AlphaMode3d::Mask { cutoff: 128 },
                    cast_shadows: true,
                },
            );
        }
    }

    fn draw(state: &Self::State, out: &mut DrawList) {
        let status = match state.won {
            Some(0) => format!("CITADEL TACTICS 2.5D  VICTORY  SCORE {}", state.score),
            Some(_) => format!("CITADEL TACTICS 2.5D  DEFEAT   SCORE {}", state.score),
            None => format!(
                "CITADEL TACTICS 2.5D  TURN {}  SCORE {}",
                state.turn, state.score
            ),
        };
        let half_w = ((status.len() as i32) * 7 + 24).max(264);
        out.push_in(
            Space::Screen,
            100,
            false,
            DrawItem::Rect {
                center: WorldPos::from_units(Fx::from_int(16 + half_w), Fx::from_int(38)),
                half: Vec2Fx::new(Fx::from_int(half_w), Fx::from_int(26)),
                color: Color::Rgba(Rgba::new(18, 24, 34, 195)),
            },
        );
        out.push_in(
            Space::Screen,
            101,
            false,
            DrawItem::Text {
                pos: WorldPos::from_units(Fx::from_int(26), Fx::from_int(24)),
                text: status,
                font: FontId::DEFAULT,
                px: 20,
                color: Color::Rgba(Rgba::new(242, 236, 222, 255)),
                align: Default::default(),
                max_width: None,
                layer: 2,
            },
        );
    }
}
