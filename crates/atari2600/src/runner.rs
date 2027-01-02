//! Lightweight `#![no_std]` Atari 2600 game loop driving `G::init`, `G::tick`, `G::draw`,
//! TIA projection, and 2-channel TIA polynomial audio synthesis without JSON or float overhead.

use crate::device::Device;
use crate::pace::{NTSC_REFRESH, Pace};
use crate::pad::Pad;
use crate::project::{Projector, Scene};
use crate::sound::{TiaPatch, TiaSynth};
use crate::tia::TiaFrame;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use fixed::StateHash;
use game::{DrawList, Event, Game, StateHasher, TickCtx};

/// Why a game could not start on Atari 2600.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StartError {
    /// `Game::TICK_RATE` does not divide cleanly into the 60 Hz NTSC refresh rate.
    TickRate(u32),
    /// `Game::init` rejected the configuration.
    Config(String),
}

impl core::fmt::Display for StartError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            StartError::TickRate(rate) => write!(
                f,
                "a 60 Hz NTSC television cannot pace {rate} ticks per second"
            ),
            StartError::Config(why) => write!(f, "config: {why}"),
        }
    }
}

impl core::error::Error for StartError {}

/// Drives a deterministic [`Game`] on an Atari 2600 [`Device`] or directly inside a 6507 cartridge shim.
pub struct Runner<G: Game> {
    state: G::State,
    seed: u32,
    tick: u32,
    pace: Pace,
    ntsc_phase: u32,
    pad: Pad,
    list: DrawList,
    projector: Projector,
    synth: TiaSynth,
    tia: TiaFrame,
    events: Vec<Event>,
    fresh: bool,
    pub started: bool,
}

impl<G: Game> core::fmt::Debug for Runner<G> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Runner")
            .field("game", &G::NAME)
            .field("tick", &self.tick)
            .field("seed", &self.seed)
            .finish()
    }
}

impl<G: Game> Runner<G> {
    /// Initializes `G` at tick 0 without allocating replay logs or JSON serialization state.
    pub fn new(config: G::Config, seed: u32) -> Result<Runner<G>, StartError> {
        let pace = Pace::new(G::TICK_RATE).ok_or(StartError::TickRate(G::TICK_RATE))?;
        let state = G::init(&config, seed).map_err(|e| StartError::Config(e.to_string()))?;
        Ok(Runner {
            state,
            seed,
            tick: 0,
            pace,
            ntsc_phase: 0,
            pad: Pad::default(),
            list: DrawList::default(),
            projector: Projector::new(),
            synth: TiaSynth::new(),
            tia: TiaFrame::new(),
            events: Vec::new(),
            fresh: true,
            started: false,
        })
    }

    /// Attaches a custom [`TiaSynth`] sound patch bank.
    pub fn with_synth(mut self, synth: TiaSynth) -> Runner<G> {
        self.synth = synth;
        self
    }

    /// Registers a single custom [`TiaPatch`] for `event`.
    pub fn with_patch(mut self, event: &'static str, patch: TiaPatch) -> Runner<G> {
        self.synth = self.synth.with_patch(event, patch);
        self
    }

    pub fn state(&self) -> &G::State {
        &self.state
    }

    pub fn tick_index(&self) -> u32 {
        self.tick
    }

    pub fn state_hash(&self) -> StateHash {
        let mut h = StateHasher::new();
        G::hash(&self.state, &mut h);
        h.finish()
    }

    pub fn tia_frame(&self) -> &TiaFrame {
        &self.tia
    }

    pub fn last_events(&self) -> &[Event] {
        &self.events
    }

    /// Runs one 60 Hz refresh against `device`: reads controls, advances due ticks, projects the
    /// `DrawList` and audio envelopes into a [`TiaFrame`], and presents it.
    pub fn frame(&mut self, device: &mut dyn Device) -> bool {
        if !core::mem::replace(&mut self.started, true) && G::LAUNCH_CONTEXT {
            device.log(&format!(
                "atari2600: `{}` asks for launch context, which cartridges do not carry",
                G::NAME
            ));
        }
        self.pad.read(device.controls());
        let ticks = self.pace.ticks(device.now_micros());
        self.events.clear();
        for _ in 0..ticks {
            let scale = G::tick_scale(&self.state).clamp(1, 8);
            for _ in 0..scale {
                let inputs = self.pad.take();
                let mut ctx = TickCtx::new(self.seed, self.tick);
                G::tick(&mut self.state, &inputs, &mut ctx);
                self.tick = self.tick.wrapping_add(1);
                self.events.extend_from_slice(ctx.events());
            }
        }
        let audio = self.synth.step(&self.events);
        if ticks > 0 || core::mem::take(&mut self.fresh) {
            self.redraw();
        }
        self.tia.audio = audio;
        device.show(&self.tia);
        true
    }

    /// Clockless fixed-rate entry point used by the compiled 6507 cartridge shim: steps one 60 Hz
    /// NTSC television refresh (or `steps` refreshes when catching up) with raw control `bits`.
    pub fn step_ntsc(&mut self, held_bits: u16) -> &TiaFrame {
        self.pad.read_bits(held_bits);
        self.events.clear();
        self.ntsc_phase = self.ntsc_phase.saturating_add(G::TICK_RATE);
        let mut ran = 0_u32;
        while self.ntsc_phase >= NTSC_REFRESH {
            self.ntsc_phase -= NTSC_REFRESH;
            let scale = G::tick_scale(&self.state).clamp(1, 8);
            for _ in 0..scale {
                let inputs = self.pad.take();
                let mut ctx = TickCtx::new(self.seed, self.tick);
                G::tick(&mut self.state, &inputs, &mut ctx);
                self.tick = self.tick.wrapping_add(1);
                self.events.extend_from_slice(ctx.events());
                ran += 1;
            }
        }
        let audio = self.synth.step(&self.events);
        if ran > 0 || core::mem::take(&mut self.fresh) {
            self.redraw();
        }
        self.tia.audio = audio;
        &self.tia
    }

    /// Advances the game by one deterministic tick with `held_bits`, steps TIA audio, and projects
    /// the updated `DrawList` into [`Runner::tia_frame`].
    pub fn step_tick(&mut self, held_bits: u16) -> &TiaFrame {
        self.pad.read_bits(held_bits);
        self.events.clear();
        let scale = G::tick_scale(&self.state).clamp(1, 8);
        for _ in 0..scale {
            let inputs = self.pad.take();
            let mut ctx = TickCtx::new(self.seed, self.tick);
            G::tick(&mut self.state, &inputs, &mut ctx);
            self.tick = self.tick.wrapping_add(1);
            self.events.extend_from_slice(ctx.events());
        }
        let audio = self.synth.step(&self.events);
        self.fresh = false;
        self.redraw();
        self.tia.audio = audio;
        &self.tia
    }

    /// Forces an immediate projection of the current state's `DrawList` into [`Runner::tia_frame`].
    pub fn redraw(&mut self) {
        self.list.clear();
        G::draw(&self.state, &mut self.list);
        self.projector.project(
            &Scene {
                list: &self.list,
                view: G::view(&self.state),
                screen: G::SCREEN,
                background: G::background(&self.state),
            },
            &mut self.tia,
        );
    }
}
