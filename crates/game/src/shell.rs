//! Menus around a deterministic game. Only gameplay advances the inner clock.

use crate::prelude::*;
use crate::text::{Align, FontId};
use crate::{
    Color, ConfigError, DrawItem, DrawList, Game, Inputs, RenderPlan, ShaderSource, Space,
    StateHasher, TickCtx, Ui, UiDraw, UiRect, View, buttons, mouse_buttons,
};
use content::ContentSet;
use fixed::{Fx, StateHash, WorldPos};
use serde::Serialize;

mod mail;
mod save;
mod video;
use mail::Mail;
pub use save::SaveSlot;
use save::{InputLog, SaveHistory};

/// Summary shown by [`Shell`] when a run ends (for example, player death).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RunEnd {
    pub title: String,
    pub details: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum ShellPhase {
    Title,
    Playing,
    Paused,
    Settings,
    Ended,
    Replaying,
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
    run_seed: u32,
    run_number: u32,
    phase: ShellPhase,
    settings_from: ShellPhase,
    settings: Settings,
    run_end: Option<RunEnd>,
    replay_index: u32,
    ui: Ui,
    previous: Inputs,
    #[serde(skip_serializing_if = "Mail::is_empty")]
    mail: Mail,
    #[serde(skip)]
    run_inputs: InputLog,
    #[serde(skip)]
    history: SaveHistory,
    /// The game's clips, so the menus can pause and stop them.
    #[serde(skip)]
    clips: video::Clips,
    /// A bit for each place in `Inputs::fingers` held since a menu closed, which the game does not see until it lifts.
    #[serde(skip_serializing_if = "no_places")]
    hidden: u8,
}

fn no_places(places: &u8) -> bool {
    *places == 0
}

/// A bit for each place with a finger in it.
fn held_places(inputs: &Inputs) -> u8 {
    let bit = |place: usize| u8::from(inputs.fingers[place].is_some()) << place;
    (0..inputs.fingers.len()).map(bit).sum()
}

impl<G: Game> Clone for Shell<G> {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
            initial: self.initial.clone(),
            inner_tick: self.inner_tick,
            run_seed: self.run_seed,
            run_number: self.run_number,
            phase: self.phase,
            settings_from: self.settings_from,
            settings: self.settings,
            run_end: self.run_end.clone(),
            replay_index: self.replay_index,
            ui: self.ui.clone(),
            previous: self.previous,
            mail: self.mail.clone(),
            run_inputs: self.run_inputs.clone(),
            history: self.history.clone(),
            clips: self.clips.clone(),
            hidden: self.hidden,
        }
    }
}

const TITLE: [(u32, &str); 2] = [(1, "Play"), (2, "Settings")];
const PAUSED: [(u32, &str); 3] = [(1, "Resume"), (2, "Settings"), (3, "Quit to title")];
const ENDED: [(u32, &str); 2] = [(1, "Replay this run"), (2, "New run")];
const SETTINGS_ORDER: [u32; 4] = [4, 5, 6, 7];
const MAX_VOLUME: Fx = Fx::from_int(100);
const VOLUME_STEP: Fx = Fx::from_int(10);

fn push_text(
    out: &mut DrawList,
    id: u32,
    pos: [i32; 2],
    px: u16,
    color: Color,
    align: Align,
    text: String,
) {
    out.push_in(
        Space::Screen,
        id,
        true,
        DrawItem::Text {
            pos: WorldPos::from_units(Fx::from_int(pos[0]), Fx::from_int(pos[1])),
            text,
            font: FontId::DEFAULT,
            px,
            color,
            align,
            max_width: None,
            layer: 0,
        },
    );
}

/// The shell's heading: `text` at 48 px, centred near the top of the virtual screen, with draw id 0. It is the
/// default [`Game::draw_title`] and heads the pause and settings screens.
pub fn draw_heading(out: &mut DrawList, text: &str) {
    out.push_in(
        Space::Screen,
        0,
        true,
        DrawItem::Text {
            pos: WorldPos::from_units(Fx::from_int(640), Fx::from_int(192)),
            text: text.to_owned(),
            font: FontId::DEFAULT,
            px: 48,
            color: Color::White,
            align: Align::Center,
            max_width: None,
            layer: 0,
        },
    );
}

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

    pub fn run_seed(&self) -> u32 {
        self.run_seed
    }

    pub fn run_end(&self) -> Option<&RunEnd> {
        self.run_end.as_ref()
    }

    fn menu(&self) -> (&'static str, &'static [(u32, &'static str)]) {
        match self.phase {
            ShellPhase::Title => (G::NAME, &TITLE),
            ShellPhase::Paused => ("Paused", &PAUSED),
            ShellPhase::Settings => ("Settings", &[]),
            ShellPhase::Ended => ("Run ended", &ENDED),
            ShellPhase::Playing | ShellPhase::Replaying => ("", &[]),
        }
    }

    fn set_phase(&mut self, phase: ShellPhase) {
        if phase == ShellPhase::Playing {
            self.mail.resume();
        }
        self.phase = phase;
        self.ui = Ui::default();
    }

    /// A shell at its title screen around `inner`, the wrapped game's first state.
    fn around(inner: G::State, seed: u32, history: SaveHistory) -> Self {
        Self {
            initial: inner.clone(),
            inner,
            inner_tick: 0,
            run_seed: seed,
            run_number: 0,
            phase: ShellPhase::Title,
            settings_from: ShellPhase::Title,
            settings: Settings::default(),
            run_end: None,
            replay_index: 0,
            ui: Ui::default(),
            previous: Inputs::default(),
            mail: Mail::default(),
            run_inputs: InputLog::default(),
            history,
            clips: video::Clips::default(),
            hidden: 0,
        }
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
                self.mail.game_replaced();
                self.inner_tick = 0;
                self.replay_index = 0;
                self.run_inputs.clear();
                self.run_end = None;
                self.set_phase(ShellPhase::Title);
            }
            _ => {}
        }
    }

    fn tick_ended(&mut self, inputs: &Inputs, content: &ContentSet) {
        let order = [ENDED[0].0, ENDED[1].0];
        let mut ui = self.ui.tick(inputs, &self.previous, &order);
        let chosen = ENDED
            .iter()
            .enumerate()
            .find_map(|(i, &(id, label))| ui.button(id, row(i, 60, 44), label).then_some(id));
        match chosen {
            Some(1) => {
                self.inner = self.initial.clone();
                self.mail.game_replaced();
                self.inner_tick = 0;
                self.replay_index = 0;
                self.set_phase(ShellPhase::Replaying);
            }
            Some(2) => self.start_new_run(content),
            _ => {}
        }
    }

    fn start_new_run(&mut self, content: &ContentSet) {
        let next_seed = self.run_seed.wrapping_add(1);
        let Ok(config) = serde_json::from_value::<G::Config>(self.history.config_value().clone())
        else {
            return;
        };
        let Ok(fresh) = G::init_content(&config, next_seed, None, content) else {
            return;
        };
        self.run_seed = next_seed;
        self.run_number = self.run_number.saturating_add(1);
        self.initial = fresh.clone();
        self.inner = fresh;
        self.mail.game_replaced();
        self.inner_tick = 0;
        self.replay_index = 0;
        self.run_inputs.clear();
        self.run_end = None;
        self.set_phase(ShellPhase::Playing);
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
    const ESCAPE: crate::EscapeKey = crate::EscapeKey::Back;
    const ORIENTATION: crate::platform::Orientation = G::ORIENTATION;
    const TOUCH: crate::platform::TouchMode = G::TOUCH;
    const TOUCH_ADJUST: bool = G::TOUCH_ADJUST;
    const MOTION: bool = G::MOTION;
    const FACE: bool = G::FACE;
    const CRANK: bool = G::CRANK;
    const KEEP_AWAKE: bool = G::KEEP_AWAKE;
    const SCREEN: crate::Screen = G::SCREEN;
    const ONE_BIT: Option<crate::one_bit::OneBit> = G::ONE_BIT;
    const ACHIEVEMENT_TOASTS: bool = G::ACHIEVEMENT_TOASTS;
    const DEBUG_OVERLAY_KEY: bool = G::DEBUG_OVERLAY_KEY;
    const DEV_CONSOLE_KEY: bool = G::DEV_CONSOLE_KEY;
    const TOOLS_KEY: bool = G::TOOLS_KEY;
    const FRAME_COST: bool = G::FRAME_COST;
    // Shell<G> keeps online play off whatever G declares (rollback netcode decision 9).
    const NETPLAY: crate::Netplay = crate::Netplay::OFF;

    fn init(config: &Self::Config, seed: u32) -> Result<Self, ConfigError> {
        let inner = G::init(config, seed)?;
        Ok(Self::around(
            inner,
            seed,
            SaveHistory::new::<G>(config, seed)?,
        ))
    }

    /// The wrapped game starts with the same content; a launch context is ignored, as `init` ignores it.
    fn init_content(
        config: &Self::Config,
        seed: u32,
        _launch: Option<&crate::launch::LaunchContext>,
        content: &ContentSet,
    ) -> Result<Self, ConfigError> {
        if content.is_empty() {
            return Self::init(config, seed);
        }
        let inner = G::init_content(config, seed, None, content)?;
        let history = SaveHistory::with_content::<G>(config, seed, content)?;
        Ok(Self::around(inner, seed, history))
    }

    /// Retunes the run being played and the state that Quit to title and Replay this run start from; New run takes
    /// the new config. "Replay this run" then plays the run's inputs on the new tuning. A [`SaveSlot`] replays from
    /// the title screen, so one made after this does not load: its hash differs.
    fn retune(state: &mut Self, config: &Self::Config) -> bool {
        G::retune(&mut state.inner, config)
            && G::retune(&mut state.initial, config)
            && state.history.set_config::<G>(config)
    }

    fn tick(state: &mut Self, inputs: &Inputs, ctx: &mut TickCtx) {
        let pressed = inputs.players[0].buttons & !state.previous.players[0].buttons;
        // Going to the background pauses play, as Back does (F-154).
        let back = pressed & (buttons::BACK | buttons::BACKGROUNDED) != 0;
        // The game hears signals only on its own ticks, so any other tick keeps them for it.
        let mut heard = false;
        let was = state.phase;
        match state.phase {
            ShellPhase::Playing
                if back || (pressed & buttons::START != 0 && !G::reserves_start(&state.inner)) =>
            {
                state.set_phase(ShellPhase::Paused);
            }
            ShellPhase::Playing => {
                heard = true;
                let mut inputs = Inputs {
                    signal: state.mail.deliver(inputs.signal),
                    ..*inputs
                };
                state.hidden &= held_places(&inputs);
                for (place, finger) in inputs.fingers.iter_mut().enumerate() {
                    *finger = finger.filter(|_| state.hidden & (1 << place) == 0);
                }
                ctx.at_seed_tick(state.run_seed, state.inner_tick, |ctx| {
                    G::tick(&mut state.inner, &inputs, ctx)
                });
                state.run_inputs.push(inputs);
                state.inner_tick += 1;
                if let Some(end) = G::run_end(&state.inner) {
                    state.run_end = Some(end);
                    state.set_phase(ShellPhase::Ended);
                }
            }
            ShellPhase::Replaying if back => state.set_phase(ShellPhase::Ended),
            ShellPhase::Replaying => {
                if let Some(recorded) = state.run_inputs.get(state.replay_index) {
                    // Or watching a run in which the player bought something would open the store (HS rule 10), and its
                    // score would be entered a second time (rule 38).
                    ctx.drop_asks();
                    ctx.at_seed_tick(state.run_seed, state.inner_tick, |ctx| {
                        G::tick(&mut state.inner, &recorded, ctx)
                    });
                    state.inner_tick += 1;
                    state.replay_index += 1;
                    if state.replay_index as usize >= state.run_inputs.len()
                        || G::run_end(&state.inner).is_some()
                    {
                        state.set_phase(ShellPhase::Ended);
                    }
                } else {
                    state.set_phase(ShellPhase::Ended);
                }
            }
            ShellPhase::Ended => state.tick_ended(inputs, ctx.content()),
            ShellPhase::Paused if back => state.set_phase(ShellPhase::Playing),
            ShellPhase::Settings if back => state.set_phase(state.settings_from),
            ShellPhase::Settings => state.tick_settings(inputs),
            _ => state.tick_menu(inputs),
        }
        if !heard {
            state.mail.hold(inputs.signal);
        }
        if state.phase != ShellPhase::Playing {
            state.hidden = 0;
        } else if was != ShellPhase::Playing {
            state.hidden = held_places(inputs);
        }
        state.clips.follow(was, state.phase, ctx);
        state.previous = *inputs;
        state.history.push(*inputs);
    }

    fn hash(state: &Self, h: &mut StateHasher) {
        h.write_u32(state.phase as u32);
        h.write_u32(state.inner_tick);
        if state.phase == ShellPhase::Settings {
            h.write_u32(state.settings_from as u32);
        }
        if state.phase == ShellPhase::Replaying {
            h.write_u32(state.replay_index);
            h.write_u32(state.run_inputs.len() as u32);
        }
        if state.run_number > 0 {
            h.write_u32(state.run_number);
            h.write_u32(state.run_seed);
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
        state.mail.hash_into(h);
        // Only when there is one, so older recordings keep their hashes.
        if state.hidden != 0 {
            h.write_u32(u32::from(state.hidden));
        }
        G::hash(&state.inner, h);
    }

    fn draw(state: &Self, out: &mut DrawList) {
        Self::draw_on(state, &crate::platform::Platform::default(), out);
    }

    fn draw_in(
        state: &Self,
        platform: &crate::platform::Platform,
        view: &crate::platform::SafeView,
        out: &mut DrawList,
    ) {
        if state.phase == ShellPhase::Playing {
            G::draw_in(&state.inner, platform, view, out);
        } else {
            Self::draw_on(state, platform, out);
        }
    }

    fn draw_with(state: &Self, ctx: &crate::progress::DrawCtx, out: &mut DrawList) {
        if state.phase == ShellPhase::Playing {
            G::draw_with(&state.inner, ctx, out);
        } else {
            ctx.draw_without_record::<Self>(state, out);
        }
    }

    fn draw_on(state: &Self, platform: &crate::platform::Platform, out: &mut DrawList) {
        if state.phase == ShellPhase::Playing {
            G::draw_on(&state.inner, platform, out);
            return;
        }
        if state.phase == ShellPhase::Replaying {
            G::draw_on(&state.inner, platform, out);
            push_text(
                out,
                u32::MAX - 10,
                [24, 20],
                24,
                Color::Yellow,
                Align::Left,
                "REPLAY".into(),
            );
            return;
        }
        if state.phase == ShellPhase::Ended {
            let (title, details) = match &state.run_end {
                Some(end) => (end.title.as_str(), end.details.as_slice()),
                None => ("Run ended", &[][..]),
            };
            push_text(
                out,
                0,
                [640, 160],
                48,
                Color::White,
                Align::Center,
                title.into(),
            );
            for (i, line) in details.iter().enumerate() {
                push_text(
                    out,
                    1 + i as u32,
                    [640, 232 + i as i32 * 32],
                    24,
                    Color::White,
                    Align::Center,
                    line.clone(),
                );
            }
            let mut ui = state.ui.draw(out, 100);
            for (i, &(id, label)) in ENDED.iter().enumerate() {
                ui.button(id, row(i, 60, 44), label);
            }
            return;
        }
        let (heading, items) = state.menu();
        if state.phase == ShellPhase::Title {
            G::draw_title(&state.inner, out);
        } else {
            draw_heading(out, heading);
        }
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
        if matches!(state.phase, ShellPhase::Playing | ShellPhase::Replaying) {
            G::mouse_space(&state.inner)
        } else {
            Space::Screen
        }
    }

    fn audio_settings(state: &Self) -> Option<Settings> {
        Some(state.settings)
    }

    fn drawing(state: &Self) -> crate::drawing::Drawing {
        G::drawing(&state.inner)
    }

    fn in_play(state: &Self) -> bool {
        state.phase == ShellPhase::Playing && G::in_play(&state.inner)
    }

    fn background(state: &Self) -> Option<Color> {
        if matches!(state.phase, ShellPhase::Playing | ShellPhase::Replaying) {
            G::background(&state.inner)
        } else {
            Some(Color::Black)
        }
    }

    fn snapshot_bytes(state: &Self, previous: &Self) -> u64 {
        G::snapshot_bytes(&state.inner, &previous.inner)
    }

    fn ghost(state: &Self) -> Option<WorldPos> {
        G::ghost(&state.inner)
    }

    fn draw_3d(state: &Self, out: &mut crate::d3::DrawList3d) {
        if matches!(state.phase, ShellPhase::Playing | ShellPhase::Replaying) {
            G::draw_3d(&state.inner, out);
        }
    }

    fn draw_3d_with(state: &Self, ctx: &crate::progress::DrawCtx, out: &mut crate::d3::DrawList3d) {
        match state.phase {
            ShellPhase::Playing => G::draw_3d_with(&state.inner, ctx, out),
            // A replay looks the same every time.
            ShellPhase::Replaying => {
                let ctx = crate::progress::DrawCtx { cost: None, ..*ctx };
                G::draw_3d_with(&state.inner, &ctx, out);
            }
            _ => {}
        }
    }

    fn pointer_3d(state: &Self) -> Option<crate::d3::PointerMode3d> {
        (state.phase == ShellPhase::Playing)
            .then(|| G::pointer_3d(&state.inner))
            .flatten()
    }

    fn spatial_3d(state: &Self, out: &mut crate::d3::SpatialWorld3d) {
        if matches!(state.phase, ShellPhase::Playing | ShellPhase::Replaying) {
            G::spatial_3d(&state.inner, out);
        }
    }

    fn ghost_3d(state: &Self) -> Option<fixed::WorldPos3> {
        matches!(state.phase, ShellPhase::Playing | ShellPhase::Replaying)
            .then(|| G::ghost_3d(&state.inner))
            .flatten()
    }

    fn ambient(state: &Self) -> u8 {
        if matches!(state.phase, ShellPhase::Playing | ShellPhase::Replaying) {
            G::ambient(&state.inner)
        } else {
            255
        }
    }

    fn tick_scale(state: &Self) -> u32 {
        if matches!(state.phase, ShellPhase::Playing | ShellPhase::Replaying) {
            G::tick_scale(&state.inner)
        } else {
            1
        }
    }

    /// The game's plan while it plays or replays, like its ambient light; the menus use the default plan.
    fn render(state: &Self, plan: &mut RenderPlan) {
        if matches!(state.phase, ShellPhase::Playing | ShellPhase::Replaying) {
            G::render(&state.inner, plan);
        }
    }

    fn shaders() -> &'static [ShaderSource] {
        G::shaders()
    }

    fn videos() -> &'static crate::video::VideoSet {
        G::videos()
    }

    fn show_video_captions(state: &Self) -> bool {
        matches!(state.phase, ShellPhase::Playing | ShellPhase::Replaying)
            && G::show_video_captions(&state.inner)
    }

    fn achievements() -> &'static [crate::progress::Achievement] {
        G::achievements()
    }

    fn score_tables() -> &'static [crate::progress::ScoreTable] {
        G::score_tables()
    }

    const SOCIAL: bool = G::SOCIAL;

    fn products() -> &'static [crate::purchases::Product] {
        G::products()
    }

    /// The game's widgets while it plays or replays; the shell's own menus declare none.
    fn ui(state: &Self, ui: &mut crate::UiTree) {
        if matches!(state.phase, ShellPhase::Playing | ShellPhase::Replaying) {
            G::ui(&state.inner, ui);
        }
    }
}
