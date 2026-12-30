//! A hill to dig in: fly with a drill, bore a tunnel through soil and rock, and find the ore. The ground is a [`Field3`]
//! in the state, so what was dug saves, replays and rewinds like everything else.

use linterna::d3::{Environment3d, Fog3d, Light3dKind, Shapes3d, Sky3d, Tonemap3d};
use linterna::game::progress::DrawCtx;
use linterna::prelude::*;
use linterna::saves::SaveGame;
use serde::{Deserialize, Serialize};

pub const SOIL: u8 = 0;
pub const ROCK: u8 = 1;
pub const ORE: u8 = 2;

/// The draw id of the ground. It stays the same from tick to tick, so that only what was dug is made again.
pub const GROUND: u32 = 2;

/// How near to the ground the eye may come.
const HEAD: Fx = Fx::ratio(2, 5);
/// How far ahead the drill reaches.
const REACH: Fx = Fx::from_int(4);
/// Half as wide as the tunnel.
const DRILL: Fx = Fx::ratio(5, 4);

#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub struct DigConfig {
    /// How many chunks of 4 by 4 by 4 metres may be dug before the ground is too hard.
    pub chunks: u32,
}

impl Default for DigConfig {
    fn default() -> Self {
        DigConfig { chunks: 512 }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DigState {
    pub ground: Field3,
    /// The eye, in metres.
    #[serde(with = "linterna::game::serde_vec3")]
    pub eye: Vec3Fx,
    pub yaw: u32,
    pub pitch: i32,
    pub look: LookTracker,
    /// Cubic metres of ore dug out.
    #[serde(with = "linterna::game::serde_fx")]
    pub ore: Fx,
    /// The last dig was refused: too much of the ground is changed already.
    pub too_hard: bool,
}

impl DigState {
    fn turn(&self) -> QuatFx {
        let (yaw, pitch) = (self.yaw, self.pitch as u32);
        QuatFx::from_yaw_pitch_roll(Angle::from_bits(yaw), Angle::from_bits(pitch), Angle::ZERO)
    }

    /// The way the player looks.
    pub fn ahead(&self) -> Vec3Fx {
        self.turn().rotate(Vec3Fx::NEG_Z)
    }

    /// Moves by `step`, or along the ground where that is in the way.
    fn fly(&mut self, step: Vec3Fx) {
        let zero = Fx::ZERO;
        let ways = [
            step,
            Vec3Fx::new(step.x, zero, zero),
            Vec3Fx::new(zero, step.y, zero),
            Vec3Fx::new(zero, zero, step.z),
        ];
        let free = |by: &Vec3Fx| self.ground.distance(self.eye.add_sat(*by)) >= HEAD;
        if let Some(by) = ways.into_iter().find(free) {
            let (eye, m) = (self.eye.add_sat(by), Fx::from_int);
            self.eye = Vec3Fx::new(
                eye.x.clamp(m(-30), m(30)),
                eye.y.clamp(m(-8), m(20)),
                eye.z.clamp(m(-30), m(30)),
            );
        }
    }

    /// What the drill takes away from where the player is.
    pub fn drill(&self) -> FieldEdit3 {
        let tip = self.eye.add_sat(self.ahead().scale_sat(REACH));
        FieldEdit3::carve(Shape3::capsule(self.eye, tip, DRILL))
    }

    /// The ground that the drill would take now, for the picture: red when it is too hard. Less than a cubic metre is not
    /// worth showing, and while the drill works there never is more.
    pub fn preview(&self) -> Option<(FieldPreview3, Rgba)> {
        let drill = self.drill();
        let color = match self.ground.clone().edit(&drill) {
            Ok(done) => {
                let taken = [SOIL, ROCK, ORE].map(|material| done.taken(material));
                if taken.into_iter().fold(Fx::ZERO, Fx::add_sat) < Fx::ONE {
                    return None;
                }
                Rgba::new(255, 214, 120, 90)
            }
            Err(_) => Rgba::new(255, 50, 30, 110),
        };
        Some((self.ground.preview(&drill).ok()?, color))
    }

    fn dig(&mut self) {
        match self.ground.edit(&self.drill()) {
            Ok(done) => {
                self.ore += done.taken(ORE);
                self.too_hard = false;
            }
            Err(_) => self.too_hard = true,
        }
    }
}

/// Two hills that melt into flat ground: soil on top, rock below, and ore in the middle.
fn hills() -> Shape3 {
    let m = Fx::from_int;
    let ball = |r, x, y, z| Shape3::ball(m(r)).at(Vec3Fx::new(m(x), m(y), m(z)));
    let rock = ball(13, 0, -7, -4).union(ball(8, 12, -4, -1), m(5));
    let rock = rock.union(Shape3::ground(m(-2)), m(4));
    Shape3::ground(Fx::ZERO)
        .union(ball(14, 0, -6, -4), m(6))
        .union(ball(9, 12, -3, -1), m(6))
        .made_of(SOIL)
        .inlay(rock.made_of(ROCK))
        .inlay(ball(3, 2, 1, -5).made_of(ORE))
}

pub struct Dig;

impl Game for Dig {
    type Config = DigConfig;
    type State = DigState;
    const NAME: &'static str = "dig";
    const TICK_RATE: u32 = 60;

    fn init(config: &DigConfig, _seed: u32) -> Result<DigState, ConfigError> {
        let m = Fx::from_int;
        let ground = Field3::new(FieldDef3 {
            cell: CellSize3::Quarter,
            samples: [256, 96, 256],
            origin: WorldPos3::from_units(m(-32), m(-12), m(-32)),
            base: hills(),
            edited_chunks: config.chunks,
        });
        let ground = ground.map_err(|e| ConfigError::Invalid {
            field: "chunks".into(),
            problem: e.to_string(),
        })?;
        Ok(DigState {
            ground,
            eye: Vec3Fx::new(Fx::ZERO, Fx::ratio(5, 2), m(24)),
            yaw: 0,
            pitch: 0,
            look: LookTracker::default(),
            ore: Fx::ZERO,
            too_hard: false,
        })
    }

    fn tick(state: &mut DigState, inputs: &Inputs, _ctx: &mut TickCtx) {
        let fast = Angle::from_degrees(150);
        let [yaw, pitch] = state.look.step(inputs, 0, fast, Self::TICK_RATE);
        let steep = i64::from(Angle::from_degrees(80).bits());
        state.yaw = (i64::from(state.yaw) + yaw) as u32;
        state.pitch = (i64::from(state.pitch) + pitch).clamp(-steep, steep) as i32;

        let player = inputs.players[0];
        if player.buttons & buttons::ACTION != 0 {
            state.dig();
        }
        let [right, up] = player.axis.map(|a| Fx::ratio(i32::from(a), 12));
        let aside = state.turn().rotate(Vec3Fx::X).scale_sat(right);
        state.fly(state.ahead().scale_sat(up).add_sat(aside));
    }

    fn hash(state: &DigState, h: &mut StateHasher) {
        h.write(&state.ground);
        for v in [state.eye.x, state.eye.y, state.eye.z, state.ore] {
            h.write_fx(v);
        }
        h.write_u32(state.yaw);
        h.write_i32(state.pitch);
        state.look.hash_into(h);
        h.write_u32(u32::from(state.too_hard));
    }

    /// Going back in time keeps many states. This tells the session how heavy the ground makes each.
    fn snapshot_bytes(state: &DigState, previous: &DigState) -> u64 {
        state.ground.bytes_beside(&previous.ground)
    }

    fn pointer_3d(_: &DigState) -> Option<PointerMode3d> {
        Some(PointerMode3d::LockedLook)
    }

    fn draw_3d(state: &DigState, out: &mut DrawList3d) {
        let rgb = |r, g, b| Color::Rgba(Rgba::rgb(r, g, b));
        let eye = WorldPos3::ORIGIN.offset(state.eye);
        out.set_camera(Camera3d {
            eye,
            orientation: state.turn(),
            projection: Projection3d::Perspective {
                fov_y: Angle::from_degrees(68),
                near: Fx::ratio(1, 10),
                far: Fx::from_int(120),
            },
            viewport: Viewport::FULL,
        });
        out.set_environment(Environment3d {
            sky: Sky3d::Gradient {
                zenith: rgb(70, 120, 190),
                horizon: rgb(214, 214, 200),
                nadir: rgb(96, 88, 80),
            },
            // The light of the sky reaches into a tunnel too, so there is little of it.
            ambient_intensity: Fx::ratio(3, 10),
            fog: Some(Fog3d {
                color: rgb(200, 204, 200),
                density: Fx::ratio(1, 200),
                start_dist: Fx::from_int(20),
                height_falloff: Fx::ratio(1, 20),
            }),
            tonemap: Tonemap3d::Aces,
        });
        let sun = DrawItem3d::Light {
            kind: Light3dKind::Directional {
                direction: Vec3Fx::new(Fx::ratio(-3, 5), Fx::from_int(-1), Fx::ratio(-1, 2)),
            },
            color: rgb(255, 240, 214),
            intensity: Fx::from_int(3),
            shadows: true,
        };
        out.push(1, sun);
        let look = FieldLook3d::colors(&[rgb(112, 138, 66), rgb(134, 118, 104), rgb(236, 176, 48)]);
        out.push(
            GROUND,
            DrawItem3d::Field {
                field: state.ground.clone(),
                look,
                cast_shadows: true,
            },
        );
        if let Some((preview, color)) = state.preview() {
            out.push_field_preview(preview, Color::Rgba(color));
        }
        let lamp = DrawItem3d::Light {
            kind: Light3dKind::Point {
                pos: eye,
                range: Fx::from_int(16),
            },
            color: rgb(255, 222, 180),
            intensity: Fx::from_int(30),
            shadows: false,
        };
        out.push(3, lamp);
    }

    fn draw_with(state: &DigState, ctx: &DrawCtx, out: &mut DrawList) {
        let tenths = state.ore.mul_sat(Fx::from_int(10)).raw() >> 16;
        let mut text = format!("ORE {}.{} m3", tenths / 10, tenths % 10);
        if state.too_hard {
            text.push_str("   TOO HARD TO DIG");
        }
        if ctx.shapes_3d == Shapes3d::Missing {
            text.push_str("   THE HILL CANNOT BE SHOWN HERE");
        }
        let hud = DrawItem::Text {
            pos: WorldPos::from_units(Fx::from_int(24), Fx::from_int(20)),
            text,
            font: FontId::DEFAULT,
            px: 28,
            color: Color::White,
            align: Default::default(),
            max_width: None,
            layer: 1,
        };
        out.push_in(Space::Screen, 1, false, hud);
    }
}

impl SaveGame for Dig {}

/// When the scripted player has dug through the hill, and when they have turned to look back.
pub const THROUGH: u32 = 600;
pub const LOOKING_BACK: u32 = THROUGH + 72;

/// A player who digs straight through the hill and turns around, for tests and pictures.
pub fn tunnel(tick: u32) -> Inputs {
    let mut inputs = Inputs::default();
    if tick < THROUGH {
        inputs.players[0].axis = [0, 1];
        inputs.players[0].buttons = buttons::ACTION;
    } else if tick < LOOKING_BACK {
        inputs.aim[0] = Some([32_767, 0]);
    }
    inputs
}
