//! Menus around a deterministic game. Only gameplay advances the inner clock.

use crate::text::{Align, FontId};
use crate::{
    Color, ConfigError, DrawItem, DrawList, Game, Inputs, Space, StateHasher, TickCtx, Ui, UiRect,
    View, buttons, mouse_buttons,
};
use fixed::{Fx, StateHash, WorldPos};
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum ShellPhase {
    Title,
    Playing,
    Paused,
    Settings,
}

/// A game with a title screen and pause controls. Its config is the wrapped game's config.
/// This wrapper also holds the state used by `Session<Shell<G>>`.
#[derive(Serialize)]
#[serde(bound(serialize = ""))]
pub struct Shell<G: Game> {
    inner: G::State,
    #[serde(skip)]
    initial: G::State,
    inner_tick: u32,
    phase: ShellPhase,
    settings_from: ShellPhase,
    ui: Ui,
    previous: Inputs,
}

impl<G: Game> Clone for Shell<G> {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
            initial: self.initial.clone(),
            inner_tick: self.inner_tick,
            phase: self.phase,
            settings_from: self.settings_from,
            ui: self.ui.clone(),
            previous: self.previous,
        }
    }
}

const TITLE: [(u32, &str); 2] = [(1, "Play"), (2, "Settings")];
const PAUSED: [(u32, &str); 3] = [(1, "Resume"), (2, "Settings"), (3, "Quit to title")];
const SETTINGS: [(u32, &str); 1] = [(4, "Back")];

fn row(index: usize) -> UiRect {
    UiRect::new(
        Fx::from_int(480),
        Fx::from_int(280 + index as i32 * 60),
        Fx::from_int(320),
        Fx::from_int(44),
    )
}

impl<G: Game> Shell<G> {
    pub fn phase(&self) -> ShellPhase {
        self.phase
    }

    pub fn inner(&self) -> &G::State {
        &self.inner
    }

    pub fn inner_hash(&self) -> StateHash {
        let mut h = StateHasher::new();
        G::hash(&self.inner, &mut h);
        h.finish()
    }

    fn menu(&self) -> (&'static str, &'static [(u32, &'static str)]) {
        match self.phase {
            ShellPhase::Title => (G::NAME, &TITLE),
            ShellPhase::Paused => ("Paused", &PAUSED),
            ShellPhase::Settings => ("Settings", &SETTINGS),
            ShellPhase::Playing => ("", &[]),
        }
    }

    fn set_phase(&mut self, phase: ShellPhase) {
        self.phase = phase;
        self.ui = Ui::default();
    }

    fn tick_menu(&mut self, inputs: &Inputs) {
        let (_, items) = self.menu();
        let mut order = [0; 3];
        for (slot, (id, _)) in order.iter_mut().zip(items) {
            *slot = *id;
        }
        let mut ui = self.ui.tick(inputs, &self.previous, &order[..items.len()]);
        let chosen = items
            .iter()
            .enumerate()
            .find_map(|(i, &(id, label))| ui.button(id, row(i), label).then_some(id));
        match chosen {
            Some(1) => self.set_phase(ShellPhase::Playing),
            Some(2) => {
                self.settings_from = self.phase;
                self.set_phase(ShellPhase::Settings);
            }
            Some(3) => {
                self.inner = self.initial.clone();
                self.inner_tick = 0;
                self.set_phase(ShellPhase::Title);
            }
            Some(4) => self.set_phase(self.settings_from),
            _ => {}
        }
    }
}

impl<G: Game> Game for Shell<G> {
    type Config = G::Config;
    type State = Self;
    const NAME: &'static str = G::NAME;
    const TICK_RATE: u32 = G::TICK_RATE;

    fn init(config: &Self::Config, seed: u32) -> Result<Self, ConfigError> {
        let inner = G::init(config, seed)?;
        Ok(Self {
            initial: inner.clone(),
            inner,
            inner_tick: 0,
            phase: ShellPhase::Title,
            settings_from: ShellPhase::Title,
            ui: Ui::default(),
            previous: Inputs::default(),
        })
    }

    fn tick(state: &mut Self, inputs: &Inputs, ctx: &mut TickCtx) {
        let pressed = inputs.players[0].buttons & !state.previous.players[0].buttons;
        let back = pressed & buttons::BACK != 0;
        match state.phase {
            ShellPhase::Playing if pressed & (buttons::START | buttons::BACK) != 0 => {
                state.set_phase(ShellPhase::Paused);
            }
            ShellPhase::Playing => {
                ctx.at_tick(state.inner_tick, |ctx| {
                    G::tick(&mut state.inner, inputs, ctx)
                });
                state.inner_tick += 1;
            }
            ShellPhase::Paused if back => state.set_phase(ShellPhase::Playing),
            ShellPhase::Settings if back => state.set_phase(state.settings_from),
            _ => state.tick_menu(inputs),
        }
        state.previous = *inputs;
    }

    fn hash(state: &Self, h: &mut StateHasher) {
        h.write_u32(state.phase as u32);
        h.write_u32(state.inner_tick);
        if state.phase == ShellPhase::Settings {
            h.write_u32(state.settings_from as u32);
        }
        state.ui.hash_into(h);
        let previous = state.previous.players[0];
        h.write_u32(u32::from(
            previous.buttons & (buttons::START | buttons::BACK),
        ));
        h.write_i32(i32::from(previous.axis[1]));
        h.write_u32(u32::from(
            state.previous.mouse.unwrap_or_default().buttons & mouse_buttons::LEFT,
        ));
        G::hash(&state.inner, h);
    }

    fn draw(state: &Self, out: &mut DrawList) {
        if state.phase == ShellPhase::Playing {
            G::draw(&state.inner, out);
            return;
        }
        let (heading, items) = state.menu();
        out.push_in(
            Space::Screen,
            0,
            true,
            DrawItem::Text {
                pos: WorldPos::from_units(Fx::from_int(640), Fx::from_int(192)),
                text: heading.to_owned(),
                font: FontId::DEFAULT,
                px: 48,
                color: Color::White,
                align: Align::Center,
                max_width: None,
                layer: 0,
            },
        );
        let mut ui = state.ui.draw(out, 1);
        for (i, &(id, label)) in items.iter().enumerate() {
            ui.button(id, row(i), label);
        }
    }

    fn view(state: &Self) -> View {
        G::view(&state.inner)
    }

    fn mouse_space(state: &Self) -> Space {
        if state.phase == ShellPhase::Playing {
            G::mouse_space(&state.inner)
        } else {
            Space::Screen
        }
    }

    fn background(state: &Self) -> Option<Color> {
        if state.phase == ShellPhase::Playing {
            G::background(&state.inner)
        } else {
            Some(Color::Black)
        }
    }
}
