//! Phone: a check of what a phone can feel, on one screen. Tilting rolls a ball onto stars, and nine buttons play the
//! nine haptics. The raw sensor numbers are on the screen, so that a wrong axis shows on a real phone. Without a sensor
//! a finger or the arrow keys roll the ball.

use linterna::game::{FillShape, Rgba};
use linterna::prelude::*;
use serde::{Deserialize, Serialize};

/// Takes the way the phone is held now as the middle, and starts the sums again.
pub const CENTER: WidgetId = WidgetId::of("phone.center", 0);

/// Every haptic, with its button's label.
pub const HAPTICS: [(Haptic, &str); 9] = [
    (Haptic::Select, "Select"),
    (Haptic::Light, "Light"),
    (Haptic::Medium, "Medium"),
    (Haptic::Heavy, "Heavy"),
    (Haptic::Soft, "Soft"),
    (Haptic::Rigid, "Rigid"),
    (Haptic::Success, "Success"),
    (Haptic::Warning, "Warning"),
    (Haptic::Failure, "Failure"),
];

/// The button for `HAPTICS[i]`.
pub const fn haptic_button(i: usize) -> WidgetId {
    WidgetId::of("phone.haptic", i as u32)
}

/// Where the ball can be, left, top, right and bottom, in screen space.
const FIELD: [i32; 4] = [40, 170, 1240, 480];
const BALL: i32 = 22;
/// The star's id in the draw list: it jumps to its next place, and everything else glides.
const STAR_ID: u32 = 3;
const STAR: i32 = 14;
/// Pixels a tick with the stick full over.
const SPEED: i32 = 8;

#[derive(Clone, Debug, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct PhoneConfig {}

#[derive(Clone, Debug, Serialize)]
pub struct PhoneState {
    /// In screen space.
    #[serde(with = "linterna::game::serde_pos")]
    ball: WorldPos,
    pub star: [i16; 2],
    pub stars: u32,
    tilt: Tilt,
    touches: Touches,
    /// This tick's reading, and since the middle was taken the turning summed up and the hardest push.
    motion: Option<Motion>,
    turned: [i32; 3],
    hardest: u8,
    ui: UiState,
}

impl PhoneState {
    /// Where the ball is, in whole pixels.
    pub fn ball(&self) -> [i32; 2] {
        let at = WorldPos::default().delta_to(self.ball);
        [at.x, at.y].map(|v| v.raw() >> 16)
    }

    /// The way to roll, x right and y up: the tilt on a phone that has it, and otherwise a finger or the keys.
    fn steer(&mut self, inputs: &Inputs) -> [Fx; 2] {
        if inputs.motion.is_some() {
            return self.tilt.stick(inputs.motion);
        }
        if let Some(touch) = self.touches.held().next() {
            let ball = self.ball();
            let away = [0, 1].map(|i| Fx::from_int(i32::from(touch.pos[i]) - ball[i]));
            let [x, y] = away.map(|v| v.mul(Fx::ratio(1, 80)).clamp(-Fx::ONE, Fx::ONE));
            return [x, -y];
        }
        inputs.players[0].axis.map(|v| Fx::from_int(v.into()))
    }

    fn roll(&mut self, [x, y]: [Fx; 2], ctx: &TickCtx) {
        let speed = Fx::from_int(SPEED);
        let at = WorldPos::default().delta_to(self.ball);
        let keep_in = |v: Fx, i: usize| {
            let [low, high] = [FIELD[i] + BALL, FIELD[i + 2] - BALL].map(Fx::from_int);
            v.clamp(low, high)
        };
        self.ball = WorldPos::from_units(
            keep_in(at.x + x.mul(speed), 0),
            keep_in(at.y - y.mul(speed), 1),
        );
        let ball = self.ball();
        if (0..2).all(|i| (ball[i] - i32::from(self.star[i])).abs() < BALL + STAR) {
            self.stars += 1;
            self.star = std::array::from_fn(|i| {
                let [low, high] = [FIELD[i] + 60, FIELD[i + 2] - 60];
                (low + (ctx.rand(1, i as u32) % (high - low) as u32) as i32) as i16
            });
        }
    }
}

pub struct Phone;

impl Game for Phone {
    type Config = PhoneConfig;
    type State = PhoneState;
    const NAME: &'static str = "phone";
    const TICK_RATE: u32 = 60;
    const TOUCH: TouchMode = TouchMode::Fingers;
    const MOTION: bool = true;

    fn init(_: &PhoneConfig, _: u32) -> Result<PhoneState, ConfigError> {
        Ok(PhoneState {
            ball: WorldPos::from_units(Fx::from_int(640), Fx::from_int(325)),
            star: [900, 260],
            stars: 0,
            tilt: Tilt::default(),
            touches: Touches::default(),
            motion: None,
            turned: [0; 3],
            hardest: 0,
            ui: UiState::default(),
        })
    }

    fn tick(state: &mut PhoneState, inputs: &Inputs, ctx: &mut TickCtx) {
        state.touches.tick(&inputs.fingers);
        state.motion = inputs.motion;
        if let Some(motion) = inputs.motion {
            let sum = |i: usize| state.turned[i].saturating_add(motion.turned[i].into());
            state.turned = std::array::from_fn(sum);
            state.hardest = state.hardest.max(motion.push);
        }
        if let Some(UiEvent::Activated(id)) = ui_tick::<Phone>(state, inputs, ctx, |s| &mut s.ui) {
            if id == CENTER {
                state.tilt.center(inputs.motion);
                (state.turned, state.hardest) = ([0; 3], 0);
            }
            if let Some(i) = (0..HAPTICS.len()).find(|&i| haptic_button(i) == id) {
                ctx.haptic(HAPTICS[i].0);
            }
        }
        let way = state.steer(inputs);
        state.roll(way, ctx);
    }

    fn hash(state: &PhoneState, h: &mut StateHasher) {
        h.write(&state.ball);
        h.write(&state.star);
        h.write(&state.stars);
        h.write(&state.tilt);
        h.write(&state.touches);
        h.write(&state.motion.map(|m| (m.down, m.turned, m.push)));
        h.write(&(state.turned, state.hardest));
        state.ui.hash_into(h);
    }

    fn draw(state: &PhoneState, out: &mut DrawList) {
        let (rect, round) = (FillShape::Rect, FillShape::Ellipse);
        let [left, top, right, bottom] = FIELD;
        let middle = [(left + right) / 2, (top + bottom) / 2];
        let half = [(right - left) / 2, (bottom - top) / 2];
        fill(
            out,
            1,
            [640, 360],
            [2000, 2000],
            Rgba::rgb(18, 20, 34),
            rect,
        );
        fill(out, 2, middle, half, Rgba::rgb(34, 40, 66), rect);
        fill(
            out,
            STAR_ID,
            state.star.map(i32::from),
            [STAR; 2],
            Rgba::rgb(255, 209, 102),
            round,
        );
        let ball = state.ball();
        fill(out, 4, ball, [BALL; 2], Rgba::rgb(238, 240, 250), round);
    }

    fn background(_: &PhoneState) -> Option<Color> {
        Some(Color::Black)
    }

    fn view(_: &PhoneState) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::from_int(10),
        }
    }

    fn mouse_space(_: &PhoneState) -> Space {
        Space::Screen
    }

    fn ui(state: &PhoneState, ui: &mut UiTree) {
        ui.begin(&state.ui);
        let list = |v: [i32; 3]| format!("{}, {}, {}", v[0], v[1], v[2]);
        let raw = Place::safe(Anchor::TopLeft).offset(40, 20);
        ui.screen(WidgetId::of("phone.raw", 0), raw, |n| {
            n.column(|n| match state.motion {
                Some(motion) => {
                    n.label(format!("Down {}", list(motion.down.map(i32::from))));
                    n.label(format!("Turned {}", list(motion.turned.map(i32::from))));
                    n.label(format!("Push {} (most {})", motion.push, state.hardest));
                    let degrees = list(state.turned.map(|v| v / 100));
                    n.label(format!("Degrees since centred {degrees}"));
                }
                None => {
                    n.label("No motion sensor: steer with a finger or the arrow keys");
                }
            });
        });
        let score = Place::safe(Anchor::TopRight).offset(-40, 20);
        ui.screen(WidgetId::of("phone.score", 0), score, |n| {
            n.column(|n| {
                n.label(format!("Stars {}", state.stars));
                n.label("Axes: x right, y up, z to you").class("small");
                n.label("Upright is down 0, -64, 0").class("small");
            });
        });
        let buttons = Place::safe(Anchor::Bottom).offset(0, -16);
        ui.screen(WidgetId::of("phone.buttons", 0), buttons, |n| {
            n.grid(5, |n| {
                let mut big = |id, label: &'static str| {
                    let height = Size::Px(Screen::LANDSCAPE.points(44));
                    n.button(id, label).width(Size::Px(232)).height(height);
                };
                for (i, (_, label)) in HAPTICS.into_iter().enumerate() {
                    big(haptic_button(i), label);
                }
                big(CENTER, "Centre");
            })
            .gap(10);
        });
    }
}

fn fill(out: &mut DrawList, id: u32, at: [i32; 2], half: [i32; 2], color: Rgba, shape: FillShape) {
    let item = DrawItem::Fill {
        center: WorldPos::from_units(Fx::from_int(at[0]), Fx::from_int(at[1])),
        half: Vec2Fx::new(Fx::from_int(half[0]), Fx::from_int(half[1])),
        shape,
        color,
        layer: 0,
    };
    out.push_in(Space::Screen, id, id == STAR_ID, item);
}
