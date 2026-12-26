//! Drop Line: a fishing game of a minute and a half for a one-bit handheld of 400 by 240 pixels. The crank is the reel:
//! turn it one way to let the line down into the dark, the other way to bring up what bit. Big fish live deep and are
//! heavy to reel in; a jellyfish on the way up costs you the catch. Without a crank, up and down do the same.
//!
//! The crate has no standard library, so the same code runs on a computer and on a device. [`runner`] is all a device
//! needs; the window for a computer is in `main.rs`, behind the feature `desktop`.
//!
//! Lengths are in parts of a pixel, [`SUB`] to one, down from the surface and from the left.

#![no_std]
#![forbid(unsafe_code)]

#[macro_use]
extern crate alloc;

pub mod look;
pub mod sprites;
pub mod tour;

use alloc::string::String;
use alloc::vec::Vec;
use handheld::prelude::*;
use serde::{Deserialize, Serialize};

/// Parts of a pixel.
pub const SUB: i32 = 256;
/// The line's shortest and longest, in pixels.
pub const LINE: [i32; 2] = [10, 590];
/// How much line one turn of the crank lets out, in pixels.
pub const TURN: i32 = 60;
/// Ticks the reel is stuck after a sting.
pub const STUNG: u32 = 20;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Config {
    /// How long a game lasts, from 5 to 600.
    pub seconds: u32,
}

impl Default for Config {
    fn default() -> Config {
        Config { seconds: 90 }
    }
}

/// What swims.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Minnow,
    Bream,
    Pike,
    Jelly,
}

impl Kind {
    /// What it is worth in the bucket.
    pub fn points(self) -> u32 {
        match self {
            Kind::Minnow => 1,
            Kind::Bream => 3,
            Kind::Pike => 8,
            Kind::Jelly => 0,
        }
    }

    /// The depths it swims at, in pixels.
    pub fn depths(self) -> [i32; 2] {
        match self {
            Kind::Minnow => [50, 230],
            Kind::Bream => [190, 410],
            Kind::Pike => [390, 560],
            Kind::Jelly => [110, 480],
        }
    }

    /// Half its size for a bite, in pixels.
    fn half(self) -> [i32; 2] {
        match self {
            Kind::Minnow => [11, 9],
            Kind::Bream => [16, 13],
            Kind::Pike => [27, 13],
            Kind::Jelly => [13, 15],
        }
    }

    /// Its slowest and fastest, in parts of a pixel a tick.
    fn speeds(self) -> [i32; 2] {
        match self {
            Kind::Minnow => [250, 520],
            Kind::Bream => [200, 400],
            Kind::Pike => [350, 700],
            Kind::Jelly => [40, 130],
        }
    }

    /// How much of a turn still reels in with it on the hook, in quarters.
    fn reels(self) -> i32 {
        match self {
            Kind::Minnow | Kind::Jelly => 4,
            Kind::Bream => 3,
            Kind::Pike => 2,
        }
    }
}

/// How many of each there are, in the order of [`State::fish`].
const SHOAL: [(Kind, usize); 4] = [
    (Kind::Minnow, 6),
    (Kind::Bream, 4),
    (Kind::Pike, 2),
    (Kind::Jelly, 4),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fish {
    pub kind: Kind,
    pub x: i32,
    pub y: i32,
    /// Along x a tick, below 0 when it swims to the left.
    pub speed: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase {
    Title,
    Fishing,
    /// Time is up.
    Over,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct State {
    pub phase: Phase,
    /// Ticks since the start, for what moves by itself.
    pub now: u32,
    pub seconds: u32,
    /// Ticks left to fish.
    pub left: u32,
    pub score: u32,
    pub best: u32,
    /// The middle of the boat.
    pub boat: i32,
    /// The hook: it trails behind the rod.
    pub hook: i32,
    pub line: i32,
    pub stung: u32,
    pub catch: Option<Kind>,
    pub fish: Vec<Fish>,
    /// Where the handle of the reel is, in hundredths of a degree.
    pub handle: i32,
    pub clicks: Notches,
    pub edges: ButtonEdges,
    seed: u32,
    draws: u32,
}

/// How far to the right of the middle of the boat the tip of the rod is, in pixels.
pub const ROD: i32 = 34;

impl State {
    /// A fish that swims in from a side, or is anywhere in the water when a game starts.
    fn spawn(&mut self, kind: Kind, anywhere: bool) -> Fish {
        let mut rng = Rng::resume(self.seed, 0, self.draws);
        let ([top, bottom], [slow, fast]) = (kind.depths(), kind.speeds());
        let left = rng.chance(1, 2);
        let speed = rng.range(slow, fast + 1);
        let side = if left { 435 } else { -35 };
        let x = if anywhere { rng.range(0, 400) } else { side };
        let y = rng.range(top, bottom + 1) * SUB;
        self.draws = rng.draws();
        Fish {
            kind,
            x: x * SUB,
            y,
            speed: if left { -speed } else { speed },
        }
    }

    fn start(&mut self) {
        self.phase = Phase::Fishing;
        self.left = self.seconds * DropLine::TICK_RATE;
        (self.score, self.stung, self.catch) = (0, 0, None);
        self.line = LINE[0] * SUB;
        let kinds = SHOAL
            .iter()
            .flat_map(|(kind, many)| (0..*many).map(|_| *kind));
        self.fish = kinds.map(|kind| self.spawn(kind, true)).collect();
    }

    /// Lets the line out by what the player asks, below 0 to reel in.
    fn reel(&mut self, inputs: &Inputs, ctx: &mut TickCtx) {
        let crank = inputs.crank.filter(|crank| !crank.docked);
        // Down on the buttons is half a turn a second.
        let step = 18_000 / DropLine::TICK_RATE as i32;
        let turned = match (
            crank.map_or(0, |c| c.change.into()),
            inputs.players[0].axis[1],
        ) {
            (0, axis) => -i32::from(axis) * 3 * step,
            (turned, _) => turned,
        };
        if self.stung > 0 {
            self.stung -= 1;
            return;
        }
        let turn = i32::from(Crank::TURN);
        self.handle = (self.handle + turned).rem_euclid(turn);
        let quarters = match self.catch {
            Some(kind) if turned < 0 => kind.reels(),
            _ => 4,
        };
        let long = self.line;
        let out = turned * TURN * quarters * SUB / 4 / turn;
        self.line = (long + out).clamp(LINE[0] * SUB, LINE[1] * SUB);
        let notch = Crank {
            change: turned.clamp(-32_000, 32_000) as i16,
            ..Crank::default()
        };
        if self.clicks.step(Some(notch)) != 0 && self.line != long {
            ctx.emit("click", 0, 0);
        }
    }

    fn swim(&mut self) {
        for i in 0..self.fish.len() {
            let fish = &mut self.fish[i];
            fish.x += fish.speed;
            if !(-40 * SUB..=440 * SUB).contains(&fish.x) {
                let kind = fish.kind;
                self.fish[i] = self.spawn(kind, false);
            }
        }
    }

    /// The fish at the hook, if any.
    fn at_hook(&self) -> Option<usize> {
        self.fish.iter().position(|fish| {
            let [w, h] = fish.kind.half();
            (fish.x - self.hook).abs() < w * SUB && (fish.y - self.line).abs() < h * SUB
        })
    }

    fn bite(&mut self, ctx: &mut TickCtx) {
        let Some(at) = self.at_hook() else {
            return;
        };
        let kind = self.fish[at].kind;
        if kind == Kind::Jelly {
            if self.stung == 0 && self.catch.take().is_some() {
                self.stung = STUNG;
                ctx.emit("sting", 0, 0);
            }
        } else if self.catch.is_none() && self.stung == 0 {
            self.catch = Some(kind);
            self.fish[at] = self.spawn(kind, false);
            ctx.emit("bite", kind.points(), 0);
        }
    }

    fn fish(&mut self, inputs: &Inputs, ctx: &mut TickCtx) {
        let steer = i32::from(inputs.players[0].axis[0]) * 2 * SUB;
        self.boat = (self.boat + steer).clamp(50 * SUB, 350 * SUB);
        self.reel(inputs, ctx);
        self.swim();
        self.bite(ctx);
        // Close to the boat is close enough.
        if self.line < (LINE[0] + 3) * SUB
            && let Some(kind) = self.catch.take()
        {
            self.score += kind.points();
            ctx.emit("land", kind.points(), 0);
        }
        self.left -= 1;
        if self.left == 0 {
            self.phase = Phase::Over;
            self.best = self.best.max(self.score);
            ctx.emit("end", self.score, 0);
        }
    }
}

pub struct DropLine;

impl Game for DropLine {
    type Config = Config;
    type State = State;
    const NAME: &'static str = "dropline";
    const TICK_RATE: u32 = 30;
    const CRANK: bool = true;
    const ONE_BIT: Option<OneBit> = Some(OneBit::PATTERN);
    const SCREEN: Screen = Screen {
        size: [400, 240],
        ..Screen::LANDSCAPE
    };

    fn init(config: &Config, seed: u32) -> Result<State, ConfigError> {
        if !(5..=600).contains(&config.seconds) {
            return Err(ConfigError::Invalid {
                field: "seconds".into(),
                problem: String::from("must be from 5 to 600"),
            });
        }
        let mut state = State {
            phase: Phase::Title,
            now: 0,
            seconds: config.seconds,
            left: 0,
            score: 0,
            best: 0,
            boat: 160 * SUB,
            hook: (160 + ROD) * SUB,
            line: LINE[0] * SUB,
            stung: 0,
            catch: None,
            fish: Vec::new(),
            handle: 0,
            clicks: Notches::new(12),
            edges: ButtonEdges::default(),
            seed,
            draws: 0,
        };
        // The title shows the water it is about to fish in.
        state.start();
        state.phase = Phase::Title;
        Ok(state)
    }

    fn tick(state: &mut State, inputs: &Inputs, ctx: &mut TickCtx) {
        state.edges.update(inputs);
        state.now += 1;
        state.hook += (state.boat + ROD * SUB - state.hook) / 6;
        if state.phase == Phase::Fishing {
            state.fish(inputs, ctx);
            if inputs.players[0].buttons & buttons::BACKGROUNDED != 0 {
                ctx.save_to(0);
            }
            return;
        }
        state.swim();
        if state.edges.pressed(0, buttons::ACTION) {
            state.start();
        } else if state.edges.pressed(0, buttons::SECONDARY) {
            ctx.load_from(0);
        }
    }

    fn hash(state: &State, h: &mut StateHasher) {
        h.write(&(state.phase as u32));
        for value in [
            state.now,
            state.seconds,
            state.left,
            state.score,
            state.best,
        ] {
            h.write(&value);
        }
        for value in [state.boat, state.hook, state.line, state.handle] {
            h.write(&value);
        }
        for value in [state.stung, state.seed, state.draws] {
            h.write(&value);
        }
        h.write(&state.catch.map_or(9, |kind| kind as u32));
        for fish in &state.fish {
            h.write(&(fish.kind as u32));
            for value in [fish.x, fish.y, fish.speed] {
                h.write(&value);
            }
        }
        state.clicks.hash(h);
        state.edges.hash_into(h);
    }

    fn draw(state: &State, out: &mut DrawList) {
        look::draw(state, out);
    }
}

impl SaveGame for DropLine {
    const SLOTS: &'static [&'static str] = &["put_away"];
}

/// The game's sounds, as the device mixes them.
pub fn sounds() -> Result<Bank, String> {
    Bank::new(include_str!("../audio.json"), SOUND_FILES)
}

/// Every sound file by its path in `audio.json`.
pub const SOUND_FILES: &[(&str, &[u8])] = &[
    ("assets/bite.wav", include_bytes!("../assets/bite.wav")),
    ("assets/click.wav", include_bytes!("../assets/click.wav")),
    ("assets/end.wav", include_bytes!("../assets/end.wav")),
    ("assets/land.wav", include_bytes!("../assets/land.wav")),
    ("assets/sting.wav", include_bytes!("../assets/sting.wav")),
];

/// The game for a device, whose crate calls this and nothing else of ours.
pub fn runner(seed: u32) -> Result<Runner<DropLine>, StartError> {
    let bank = sounds().map_err(StartError::Config)?;
    Ok(Runner::new(Config::default(), seed)?
        .with_saves()
        .with_sounds(bank))
}
