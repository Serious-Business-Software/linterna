//! Tag: two players share one arena on a split screen. Whoever is it (red) chases the other; a touch passes it on,
//! the tagged player flashes white, and the new chaser waits a moment before it can tag back. The game shows the
//! render plan: a camera per player, a minimap drawn into a render target, a hit-flash material and a CRT finish.
//! None of it touches the simulation: `render` only reads the state.

use crate::sprites::{DODGE_CHASER, DODGE_FLOOR, DODGE_PLAYER};
use linterna::game::render::Filter;
use linterna::game::{Rgba, serde_fx};
use linterna::prelude::*;
use serde::{Deserialize, Serialize};

/// The hit-flash material: `shaders/flash.wgsl`, whitening a sprite by its first custom value.
pub const FLASH: MaterialId = MaterialId::new("flash");
/// The minimap, drawn from its own list of dots and shown at the top of the screen.
pub const MINIMAP: TargetId = TargetId(0);
/// The minimap's size in pixels; the arena's default 3:2 shape fills it.
pub const MINIMAP_SIZE: [u16; 2] = [96, 64];
/// Every shader the game registers, embedded so a released game needs no files.
pub const SHADERS: &[ShaderSource] = &[ShaderSource::material(
    "flash",
    include_str!("../shaders/flash.wgsl"),
)];

#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
pub struct TagConfig {
    /// Half the arena's width and height, in world units.
    pub half_width: i32,
    pub half_height: i32,
    /// Both players' speed in units per tick, as raw Q16.16 (`65536` is one unit).
    #[serde(with = "serde_fx")]
    #[schemars(with = "i32")]
    pub speed: Fx,
    /// How long a tagged player flashes, and how long the new chaser waits before it can move, in ticks.
    pub flash_ticks: u32,
    pub wait_ticks: u32,
}

impl Default for TagConfig {
    fn default() -> Self {
        TagConfig {
            half_width: 12,
            half_height: 8,
            speed: Fx(Fx::ONE.raw() / 8),
            flash_ticks: 30,
            wait_ticks: 45,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct TagState {
    pub config: TagConfig,
    pub players: [Player; 2],
    /// The player who is it.
    pub it: usize,
    /// Ticks before the chaser may move again.
    pub wait: u32,
    pub tags: u32,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Player {
    #[serde(with = "linterna::game::serde_pos")]
    pub pos: WorldPos,
    /// Ticks of flash left.
    pub flash: u32,
}

const HALF: Fx = Fx(Fx::ONE.raw() / 2);
/// Squared raw distance at which the chaser tags the other player (0.9 units).
const TAG_SQ: u64 = (Fx::ONE.raw() as u64 * 9 / 10).pow(2);

fn at(x: i32, y: i32) -> WorldPos {
    WorldPos::from_units(Fx::from_int(x), Fx::from_int(y))
}

pub struct Tag;

impl Game for Tag {
    type Config = TagConfig;
    type State = TagState;
    const NAME: &'static str = "tag";
    const TICK_RATE: u32 = 60;

    fn init(config: &TagConfig, _seed: u32) -> Result<TagState, ConfigError> {
        ConfigError::range("half_width", config.half_width, 4, 100)?;
        ConfigError::range("half_height", config.half_height, 4, 100)?;
        ConfigError::range("speed", config.speed.raw(), 1, Fx::ONE.raw())?;
        ConfigError::range("flash_ticks", config.flash_ticks, 1, 600)?;
        let x = config.half_width / 2;
        Ok(TagState {
            config: config.clone(),
            players: [-x, x].map(|x| Player {
                pos: at(x, 0),
                flash: 0,
            }),
            it: 0,
            wait: 0,
            tags: 0,
        })
    }

    fn tick(state: &mut TagState, inputs: &Inputs, _ctx: &mut TickCtx) {
        state.wait = state.wait.saturating_sub(1);
        let limit = |half: i32| Fx::from_int(half) - HALF;
        let (w, h) = (
            limit(state.config.half_width),
            limit(state.config.half_height),
        );
        for (n, player) in state.players.iter_mut().enumerate() {
            player.flash = player.flash.saturating_sub(1);
            if n == state.it && state.wait > 0 {
                continue;
            }
            let axis = inputs.players[n].axis;
            let axis = Vec2Fx::new(
                Fx::from_int(i32::from(axis[0])),
                Fx::from_int(i32::from(axis[1])),
            );
            let moved = (player.pos - at(0, 0)) + axis.normalize_or_zero() * state.config.speed;
            player.pos = at(0, 0) + Vec2Fx::new(moved.x.clamp(-w, w), moved.y.clamp(-h, h));
        }
        let close = (state.players[0].pos - state.players[1].pos).length_sq_raw() < TAG_SQ;
        if close && state.wait == 0 {
            state.it = 1 - state.it;
            state.players[state.it].flash = state.config.flash_ticks;
            state.wait = state.config.wait_ticks;
            state.tags += 1;
        }
    }

    fn hash(state: &TagState, h: &mut StateHasher) {
        for player in &state.players {
            h.write_pos(player.pos);
            h.write_u32(player.flash);
        }
        h.write_u32(state.it as u32);
        h.write_u32(state.wait);
        h.write_u32(state.tags);
    }

    fn draw(state: &TagState, out: &mut DrawList) {
        let (w, h) = (state.config.half_width, state.config.half_height);
        let half = Vec2Fx::new(HALF, HALF);
        let mut id = 1000;
        for y in -h..h {
            for x in -w..w {
                let center = at(x, y) + Vec2Fx::new(HALF, HALF);
                let floor = crate::sprite(center, half, DODGE_FLOOR, 0, false, -1);
                out.push(id, true, floor);
                id += 1;
            }
        }
        for (n, player) in state.players.iter().enumerate() {
            let sprite = if n == state.it {
                DODGE_CHASER
            } else {
                DODGE_PLAYER
            };
            let item = crate::sprite(player.pos, half, sprite, 0, n == 1, 1);
            let flash = player.flash;
            if flash == 0 {
                out.push(n as u32 + 1, false, item);
                continue;
            }
            // The flash's strength, 1 on the tick of the hit and fading to 0, as the material's first value.
            let strength = Fx((i64::from(Fx::ONE.raw()) * i64::from(flash)
                / i64::from(state.config.flash_ticks)) as i32);
            let flashing = MaterialUse::new(FLASH, [strength, Fx::ZERO, Fx::ZERO, Fx::ZERO]);
            out.push_material(Space::World, n as u32 + 1, false, item, flashing);
        }
        // A line between the halves and the minimap at the top middle, at twice its size.
        let divider = DrawItem::Rect {
            center: at(640, 360),
            half: Vec2Fx::new(Fx::from_int(2), Fx::from_int(360)),
            color: Color::Black,
        };
        out.push_in(Space::Screen, 10, false, divider);
        let [mw, mh] = MINIMAP_SIZE.map(|n| Fx::from_int(i32::from(n)));
        let minimap = DrawItem::Target {
            center: WorldPos::from_units(Fx::from_int(640), mh + Fx::from_int(12)),
            half: Vec2Fx::new(mw, mh),
            target: MINIMAP,
            source: None,
            angle: Angle::ZERO,
            flip_x: false,
            flip_y: false,
            tint: Rgba::rgb(255, 255, 255),
            layer: 0,
        };
        out.push_in(Space::Screen, 11, false, minimap);
    }

    /// The whole arena: what the minimap shows, and what a capture without the plan's cameras would frame.
    fn view(state: &TagState) -> View {
        View {
            center: at(0, 0),
            half_height: Fx::from_int(state.config.half_height),
        }
    }

    fn render(state: &TagState, plan: &mut RenderPlan) {
        let halves = [Viewport::LEFT_HALF, Viewport::RIGHT_HALF];
        for (n, (player, viewport)) in state.players.iter().zip(halves).enumerate() {
            let view = View {
                center: player.pos,
                half_height: Fx::from_int(5),
            };
            let camera = CameraDesc::new(view).viewport(viewport);
            plan.camera(CameraId(n as u8), camera);
        }
        let map = TargetDesc::new(MINIMAP_SIZE, Tag::view(state))
            .list()
            .clear(Rgba::new(16, 24, 40, 230))
            .filter(Filter::Nearest);
        let dots = plan.target(MINIMAP, map);
        for (n, player) in state.players.iter().enumerate() {
            let color = if n == state.it {
                Color::Red
            } else {
                Color::White
            };
            let dot = DrawItem::Circle {
                center: player.pos,
                radius: Fx::ONE,
                color,
            };
            dots.push(n as u32 + 1, false, dot);
        }
        let crt = PostPass::Crt {
            curvature: Fx(Fx::ONE.raw() / 5),
            scanlines: 90,
            mask: 40,
        };
        plan.post(PostStage::Final, crt);
    }

    fn shaders() -> &'static [ShaderSource] {
        SHADERS
    }
}
