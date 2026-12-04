//! Menus around a deterministic game. Only gameplay advances the inner clock.

use crate::text::{Align, FontId};
use crate::{
    Color, ConfigError, DrawItem, DrawList, Game, Inputs, Space, StateHasher, TickCtx, Ui, UiDraw,
    UiRect, View, buttons, mouse_buttons,
};
use fixed::{Fx, StateHash, WorldPos};
use serde::Serialize;

mod save;
use save::SaveHistory;
pub use save::SaveSlot;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum ShellPhase {
    Title,
    Playing,
    Paused,
    Settings,
}

/// The shell's audio bus volumes as percentages. They are excluded from the state hash.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Settings {
    pub master: u8,
    pub music: u8,
    pub effects: u8,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            master: 100,
            music: 100,
            effects: 100,
        }
    }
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
    settings: Settings,
    ui: Ui,
    previous: Inputs,
    #[serde(skip)]
    history: SaveHistory,
}

impl<G: Game> Clone for Shell<G> {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
            initial: self.initial.clone(),
            inner_tick: self.inner_tick,
            phase: self.phase,
            settings_from: self.settings_from,
            settings: self.settings,
            ui: self.ui.clone(),
            previous: self.previous,
            history: self.history.clone(),
        }
    }
}

const TITLE: [(u32, &str); 2] = [(1, "Play"), (2, "Settings")];
const PAUSED: [(u32, &str); 3] = [(1, "Resume"), (2, "Settings"), (3, "Quit to title")];
const SETTINGS_ORDER: [u32; 4] = [4, 5, 6, 7];
const MAX_VOLUME: Fx = Fx::from_int(100);
const VOLUME_STEP: Fx = Fx::from_int(10);

fn row(index: usize, offset: i32, height: i32) -> UiRect {
    UiRect::new(
        Fx::from_int(480),
        Fx::from_int(280 + index as i32 * 60 + offset),
        Fx::from_int(320),
        Fx::from_int(height),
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

    pub fn settings(&self) -> Settings {
        self.settings
    }

    fn menu(&self) -> (&'static str, &'static [(u32, &'static str)]) {
        match self.phase {
            ShellPhase::Title => (G::NAME, &TITLE),
            ShellPhase::Paused => ("Paused", &PAUSED),
            ShellPhase::Settings => ("Settings", &[]),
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
            .find_map(|(i, &(id, label))| ui.button(id, row(i, 0, 44), label).then_some(id));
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
            _ => {}
        }
    }

    fn tick_settings(&mut self, inputs: &Inputs) {
        let mut ui = self.ui.tick(inputs, &self.previous, &SETTINGS_ORDER);
        let volumes = [
            &mut self.settings.master,
            &mut self.settings.music,
            &mut self.settings.effects,
        ];
        for (i, value) in volumes.into_iter().enumerate() {
            let next = ui.slider(
                SETTINGS_ORDER[i],
                row(i, 0, 26),
                Fx::from_int(i32::from(*value)),
                Fx::ZERO,
                MAX_VOLUME,
                VOLUME_STEP,
            );
            *value = (next.raw() / Fx::ONE.raw()) as u8;
        }
        if ui.button(SETTINGS_ORDER[3], row(3, 0, 44), "Back") {
            self.set_phase(self.settings_from);
        }
    }

    fn draw_settings(&self, ui: &mut UiDraw<'_>) {
        let volumes = [
            ("Master", self.settings.master),
            ("Music", self.settings.music),
            ("Effects", self.settings.effects),
        ];
        for (i, (label, value)) in volumes.into_iter().enumerate() {
            ui.label(row(i, -24, 24), &format!("{label} {value}%"));
            ui.slider(
                SETTINGS_ORDER[i],
                row(i, 0, 26),
                Fx::from_int(i32::from(value)),
                Fx::ZERO,
                MAX_VOLUME,
            );
        }
        ui.button(SETTINGS_ORDER[3], row(3, 0, 44), "Back");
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
            settings: Settings::default(),
            ui: Ui::default(),
            previous: Inputs::default(),
            history: SaveHistory::new::<G>(config, seed)?,
        })
    }

    fn tick(state: &mut Self, inputs: &Inputs, ctx: &mut TickCtx) {
        let pressed = inputs.players[0].buttons & !state.previous.players[0].buttons;
        let back = pressed & buttons::BACK != 0;
        match state.phase {
            ShellPhase::Playing
                if back || (pressed & buttons::START != 0 && !G::reserves_start(&state.inner)) =>
            {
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
            ShellPhase::Settings => state.tick_settings(inputs),
            _ => state.tick_menu(inputs),
        }
        state.previous = *inputs;
        state.history.push(*inputs);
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
        if state.phase == ShellPhase::Settings {
            state.draw_settings(&mut ui);
        } else {
            for (i, &(id, label)) in items.iter().enumerate() {
                ui.button(id, row(i, 0, 44), label);
            }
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

    fn audio_settings(state: &Self) -> Option<Settings> {
        Some(state.settings)
    }

    fn background(state: &Self) -> Option<Color> {
        if state.phase == ShellPhase::Playing {
            G::background(&state.inner)
        } else {
            Some(Color::Black)
        }
    }

    fn ambient(state: &Self) -> u8 {
        if state.phase == ShellPhase::Playing {
            G::ambient(&state.inner)
        } else {
            255
        }
    }

    fn tick_scale(state: &Self) -> u32 {
        if state.phase == ShellPhase::Playing {
            G::tick_scale(&state.inner)
        } else {
            1
        }
    }
}
