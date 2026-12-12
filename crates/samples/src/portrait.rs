//! Portrait: a phone-shaped game on the 720 by 1280 portrait screen (`Screen::PORTRAIT`). A title menu, a round
//! where you tap the big button to score with a pause button in the top corner, and a settings dialog over either.
//! Every tap target is at least 44 points (100 virtual pixels) and sits 16 points in from the frame's edges, so it
//! stays clear of rounded corners and the home indicator. The backdrop draws past the frame: on a phone taller
//! than 9:16 it fills the bars above the bottom-aligned frame (the screen's bleed).

use linterna::game::widget::{Node, UiEvent};
use linterna::game::{FillShape, Rgba};
use linterna::prelude::*;
use serde::{Deserialize, Serialize};

pub const TITLE: WidgetId = WidgetId::of("portrait.title", 0);
pub const PLAY: WidgetId = WidgetId::of("portrait.play", 0);
pub const SETTINGS: WidgetId = WidgetId::of("portrait.settings", 0);
pub const HUD: WidgetId = WidgetId::of("portrait.hud", 0);
pub const SCORE: WidgetId = WidgetId::of("portrait.score", 0);
pub const PAUSE: WidgetId = WidgetId::of("portrait.pause", 0);
pub const FIELD: WidgetId = WidgetId::of("portrait.field", 0);
pub const TAP: WidgetId = WidgetId::of("portrait.tap", 0);
pub const DIALOG: WidgetId = WidgetId::of("portrait.dialog", 0);
pub const SOUND: WidgetId = WidgetId::of("portrait.sound", 0);
pub const HAPTICS: WidgetId = WidgetId::of("portrait.haptics", 0);
pub const RESUME: WidgetId = WidgetId::of("portrait.resume", 0);
pub const QUIT: WidgetId = WidgetId::of("portrait.quit", 0);

/// The least size of a tap target: 44 points on the portrait screen.
pub const TARGET: u16 = Screen::PORTRAIT.points(44);
/// How far every tap target keeps from the frame's edges: 16 points.
pub const MARGIN: i16 = Screen::PORTRAIT.points(16) as i16;

const SKY: Rgba = Rgba::rgb(36, 52, 92);
const DUSK: Rgba = Rgba::rgb(92, 64, 120);
const GROUND: Rgba = Rgba::rgb(30, 70, 60);

#[derive(Clone, Debug, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct PortraitConfig {}

/// Which screen is showing under the dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Scene {
    Title,
    Round,
}

#[derive(Clone, Debug, Serialize)]
pub struct PortraitState {
    pub scene: Scene,
    pub settings_open: bool,
    pub sound: bool,
    pub haptics: bool,
    pub score: u32,
    pub ui: UiState,
}

impl PortraitState {
    /// Every tap target on screen now, for tests and the guide's checks.
    pub fn targets(&self) -> Vec<WidgetId> {
        match (self.settings_open, self.scene) {
            (true, Scene::Title) => vec![SOUND, HAPTICS, RESUME],
            (true, Scene::Round) => vec![SOUND, HAPTICS, RESUME, QUIT],
            (false, Scene::Title) => vec![PLAY, SETTINGS],
            (false, Scene::Round) => vec![PAUSE, TAP],
        }
    }

    fn on_event(&mut self, event: UiEvent) {
        match (self.settings_open, event) {
            (true, UiEvent::Changed { id: SOUND, value }) => self.sound = value != 0,
            (true, UiEvent::Changed { id: HAPTICS, value }) => self.haptics = value != 0,
            (true, UiEvent::Activated(RESUME) | UiEvent::Back { .. }) => self.settings_open = false,
            (true, UiEvent::Activated(QUIT)) => {
                (self.scene, self.score, self.settings_open) = (Scene::Title, 0, false)
            }
            (false, UiEvent::Activated(PLAY)) => self.scene = Scene::Round,
            (false, UiEvent::Activated(SETTINGS | PAUSE)) => self.settings_open = true,
            (false, UiEvent::Activated(TAP)) => self.score += 1,
            _ => {}
        }
    }
}

/// A big button: at least [`TARGET`] tall and `width` wide.
fn big(n: &mut Node, id: WidgetId, label: &'static str, width: u16) {
    n.button(id, label)
        .width(Size::Px(width))
        .height(Size::Px(TARGET));
}

fn fill(x: i32, y: i32, w: i32, h: i32, color: Rgba, shape: FillShape) -> DrawItem {
    let half = Vec2Fx::new(Fx(w << 15), Fx(h << 15));
    DrawItem::Fill {
        center: WorldPos::from_units(Fx::from_int(x) + half.x, Fx::from_int(y) + half.y),
        half,
        shape,
        color,
        layer: 0,
    }
}

pub struct Portrait;

impl Game for Portrait {
    type Config = PortraitConfig;
    type State = PortraitState;
    const NAME: &'static str = "portrait";
    const TICK_RATE: u32 = 60;
    const SCREEN: Screen = Screen::PORTRAIT;

    fn init(_config: &PortraitConfig, _seed: u32) -> Result<PortraitState, ConfigError> {
        Ok(PortraitState {
            scene: Scene::Title,
            settings_open: false,
            sound: true,
            haptics: true,
            score: 0,
            ui: UiState::default(),
        })
    }

    fn tick(state: &mut PortraitState, inputs: &Inputs, ctx: &mut TickCtx) {
        if let Some(event) = ui_tick::<Portrait>(state, inputs, ctx, |s| &mut s.ui) {
            state.on_event(event);
        }
    }

    fn hash(state: &PortraitState, h: &mut StateHasher) {
        state.ui.hash_into(h);
        let flags = [
            state.scene == Scene::Round,
            state.settings_open,
            state.sound,
            state.haptics,
        ];
        h.write_u32(
            flags
                .iter()
                .enumerate()
                .map(|(i, &f)| u32::from(f) << i)
                .sum(),
        );
        h.write_u32(state.score);
    }

    /// The backdrop, in screen space and well past the frame, so the bleed fills a tall phone's bars: sky above,
    /// a dusk band and the ground below, with a moon in the frame's top half.
    fn draw(_state: &PortraitState, out: &mut DrawList) {
        out.push_in(
            Space::Screen,
            1,
            true,
            fill(-2000, -3000, 4720, 3900, SKY, FillShape::Rect),
        );
        out.push_in(
            Space::Screen,
            2,
            true,
            fill(-2000, 900, 4720, 160, DUSK, FillShape::Rect),
        );
        out.push_in(
            Space::Screen,
            3,
            true,
            fill(-2000, 1060, 4720, 3000, GROUND, FillShape::Rect),
        );
        let moon = Rgba::rgb(236, 228, 196);
        out.push_in(
            Space::Screen,
            4,
            true,
            fill(460, 240, 140, 140, moon, FillShape::Ellipse),
        );
    }

    fn view(_state: &PortraitState) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::from_int(10),
        }
    }

    fn ui(state: &PortraitState, ui: &mut UiTree) {
        ui.begin(&state.ui);
        match state.scene {
            Scene::Title => ui.screen(TITLE, Place::safe(Anchor::Center), |n| {
                n.column(|n| {
                    n.label("Portrait").class("title");
                    big(n, PLAY, "Play", 400);
                    big(n, SETTINGS, "Settings", 400);
                })
                .gap(32);
            }),
            Scene::Round => {
                ui.screen(
                    HUD,
                    Place::safe(Anchor::TopLeft).offset(MARGIN, MARGIN),
                    |n| {
                        n.label(format!("Score {}", state.score)).class("heading");
                    },
                );
                let corner = Place::safe(Anchor::TopRight).offset(-MARGIN, MARGIN);
                ui.screen(WidgetId::of("portrait.corner", 0), corner, |n| {
                    big(n, PAUSE, "Pause", 160)
                });
                ui.screen(
                    FIELD,
                    Place::safe(Anchor::Bottom).offset(0, -MARGIN - 120),
                    |n| {
                        big(n, TAP, "Tap", 480);
                    },
                );
            }
        }
        if state.settings_open {
            ui.modal(DIALOG, Place::safe(Anchor::Center), |n| {
                n.column(|n| {
                    n.label("Settings").class("heading");
                    n.toggle(SOUND, "Sound", state.sound)
                        .width(Size::Px(440))
                        .height(Size::Px(TARGET));
                    n.toggle(HAPTICS, "Vibration", state.haptics)
                        .width(Size::Px(440))
                        .height(Size::Px(TARGET));
                    let round = state.scene == Scene::Round;
                    big(n, RESUME, if round { "Resume" } else { "Close" }, 440);
                    if round {
                        big(n, QUIT, "Quit to title", 440);
                    }
                })
                .class("panel")
                .gap(24)
                .padding([40, 40, 40, 40]);
            });
        }
    }
}
