//! Runs any `#![no_std]` Linterna [`Game`] at 60 Hz NTSC, producing authentic STIC + PSG frames.

use crate::controller::{Controller, ControllerPad};
use crate::device::Device;
use crate::pace::Pace;
use crate::projector::Projector;
use crate::psg::{SoundCue, SoundSynth};
use crate::stic::{HardwareFrameWords, SticFrame};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use fixed::StateHash;
use game::{DrawList, Event, Game, StateHasher, TickCtx};

/// Why a game could not be started on the Intellivision runner.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StartError {
    /// `Game::TICK_RATE` cannot be paced evenly by a 60 Hz NTSC VBlank interrupt.
    TickRate(u32),
    /// `Game::init` rejected its configuration.
    Config(String),
}

impl core::fmt::Display for StartError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            StartError::TickRate(rate) => write!(
                f,
                "a 60 Hz NTSC Intellivision display cannot pace {rate} ticks a second"
            ),
            StartError::Config(why) => write!(f, "config: {why}"),
        }
    }
}

impl core::error::Error for StartError {}

/// Portable `#![no_std]` Intellivision game runner without `serde_json` or floating-point overhead.
pub struct Runner<G: Game> {
    seed: u32,
    tick: u32,
    state: G::State,
    pace: Pace,
    pad: ControllerPad,
    projector: Projector,
    synth: SoundSynth,
    draw_list: DrawList,
    stic: SticFrame,
    hw_words: HardwareFrameWords,
    fresh: bool,
    started: bool,
    unheard: Vec<&'static str>,
}

impl<G: Game> Runner<G> {
    /// Initializes `G` at tick 0 with `config` and `seed`.
    pub fn new(config: G::Config, seed: u32) -> Result<Runner<G>, StartError> {
        let pace = Pace::new(G::TICK_RATE).ok_or(StartError::TickRate(G::TICK_RATE))?;
        let state = G::init(&config, seed).map_err(|e| StartError::Config(e.to_string()))?;
        let mut runner = Runner {
            seed,
            tick: 0,
            state,
            pace,
            pad: ControllerPad::default(),
            projector: Projector::new(),
            synth: SoundSynth::new(),
            draw_list: DrawList::default(),
            stic: SticFrame::default(),
            hw_words: HardwareFrameWords::default(),
            fresh: true,
            started: false,
            unheard: Vec::new(),
        };
        runner.project_current();
        Ok(runner)
    }

    /// Attaches custom AY-3-8914 sound cues for `TickCtx::emit` events.
    pub fn with_cues(mut self, cues: &[SoundCue]) -> Self {
        self.synth = self.synth.with_cues(cues);
        self
    }

    /// Display refresh rate in Hz (`60` for NTSC Intellivision).
    pub const fn refresh_rate(&self) -> u32 {
        self.pace.refresh_rate()
    }

    /// Current simulation state.
    pub const fn state(&self) -> &G::State {
        &self.state
    }

    /// Number of simulation ticks completed so far.
    pub const fn tick_index(&self) -> u32 {
        self.tick
    }

    /// Deterministic hash of the current simulation state via `G::hash`.
    pub fn state_hash(&self) -> StateHash {
        let mut hasher = StateHasher::new();
        G::hash(&self.state, &mut hasher);
        hasher.finish()
    }

    /// Latest decoded states of both hand controllers.
    pub const fn controllers(&self) -> &[Controller; 2] {
        self.pad.latest()
    }

    /// Last projected STIC + PSG hardware frame.
    pub const fn stic_frame(&self) -> &SticFrame {
        &self.stic
    }

    /// Fixed-layout 16-bit hardware register block in RAM for direct CP1610 VBlank DMA/block copy.
    pub const fn hardware_words(&self) -> &HardwareFrameWords {
        &self.hw_words
    }

    /// Runs one host/Pretend refresh using `device.now_micros()` and `device.controllers()`.
    pub fn frame(&mut self, device: &mut dyn Device) -> bool {
        if !self.started {
            self.started = true;
            if G::LAUNCH_CONTEXT {
                device
                    .log("intellivision: launch context and profiles are not carried on cartridge");
            }
        }
        self.pad.sample(device.controllers());
        let ticks = self.pace.ticks(device.now_micros());
        self.advance_ticks(ticks, Some(device));
        if ticks > 0 || self.fresh {
            self.project_current();
            self.fresh = false;
            device.present(&self.stic);
            true
        } else {
            self.stic.psg = self.synth.step_frame();
            self.stic.write_hardware_words(&mut self.hw_words);
            false
        }
    }

    /// Direct 60 Hz hardware VBlank entry point used by compiled CP1610 cartridge ROMs:
    /// decodes raw active-low port bytes `p1_port` (`$01FF`) and `p2_port` (`$01FE`), steps due simulation ticks,
    /// projects STIC + PSG registers into [`HardwareFrameWords`], and returns a reference to them.
    pub fn step_ports(&mut self, p1_port: u8, p2_port: u8) -> &HardwareFrameWords {
        self.pad.sample_ports(p1_port, p2_port);
        let ticks = self.pace.step_vblank();
        self.advance_ticks(ticks, None);
        if ticks > 0 || self.fresh {
            self.project_current();
            self.fresh = false;
        } else {
            self.stic.psg = self.synth.step_frame();
            self.stic.write_hardware_words(&mut self.hw_words);
        }
        &self.hw_words
    }

    fn advance_ticks(&mut self, ticks: u32, mut device: Option<&mut dyn Device>) {
        for _ in 0..ticks {
            let scale = G::tick_scale(&self.state).clamp(1, 8);
            for _ in 0..scale {
                let inputs = self.pad.take().clamped();
                let mut ctx = TickCtx::new(self.seed, self.tick);
                G::tick(&mut self.state, &inputs, &mut ctx);
                self.tick = self.tick.wrapping_add(1);
                for &event in ctx.events() {
                    self.synth.trigger(event);
                    if let Some(dev) = device.as_deref_mut() {
                        self.note_unhandled(event, dev);
                    }
                }
            }
        }
    }

    fn project_current(&mut self) {
        self.draw_list.clear();
        G::draw(&self.state, &mut self.draw_list);
        let view = G::view(&self.state);
        let bg = G::background(&self.state);
        let mut frame = self
            .projector
            .project(&self.draw_list, G::SCREEN.size, view, bg);
        frame.psg = self.synth.step_frame();
        frame.write_hardware_words(&mut self.hw_words);
        self.stic = frame;
    }

    fn note_unhandled(&mut self, event: Event, device: &mut dyn Device) {
        let kind = event.kind;
        let host_only = kind.starts_with(game::signal::ASK)
            || kind.starts_with("save.")
            || kind.starts_with("launch.")
            || [
                game::haptics::HAPTIC,
                game::haptics::RUMBLE,
                game::progress::UNLOCK,
                game::progress::PROGRESS,
                game::progress::ADD_PROGRESS,
                game::progress::SCORE,
            ]
            .contains(&kind);
        if host_only && !self.unheard.contains(&kind) {
            self.unheard.push(kind);
            device.log(&format!(
                "intellivision: `{kind}` is not carried on cartridge"
            ));
        }
    }
}
