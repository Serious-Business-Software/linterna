//! Runs any deterministic [`Game`] on Sega Master System Mode-4 VDP + SN76489 PSG hardware.

use crate::abi::write_delta;
use crate::device::Device;
use crate::pace::Pace;
use crate::pad::Pad;
use crate::projector::Projector;
use crate::psg::PsgSynth;
use crate::vdp::VdpFrame;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use game::progress::DrawCtx;
use game::session::{Session, SessionError};
use game::{DrawList, Event, Game, TickCtx, WindowView};

/// Why a game could not start on Sega Master System.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StartError {
    /// `Game::TICK_RATE` cannot be paced cleanly from a 60 Hz NTSC VBlank.
    TickRate(u32),
    /// `Game::init` rejected its configuration.
    Config(String),
}

impl core::fmt::Display for StartError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            StartError::TickRate(rate) => write!(
                f,
                "a 60 Hz Sega Master System VBlank cannot follow {rate} ticks a second"
            ),
            StartError::Config(why) => write!(f, "config: {why}"),
        }
    }
}

impl core::error::Error for StartError {}

/// Wraps a [`Session<G>`] with 60 Hz NTSC pacing, 2-player `SmsPad` + `NMI` Pause polling, Mode-4 VDP projection, and SN76489 PSG synthesis.
pub struct Runner<G: Game> {
    session: Session<G>,
    pace: Pace,
    pad: Pad,
    projector: Projector,
    psg: PsgSynth,
    draw_list: DrawList,
    pending_events: Vec<Event>,
    fresh: bool,
}

impl<G: Game> Runner<G> {
    /// Starts an unrecorded session at tick 0 so cartridge RAM usage remains constant over arbitrarily long play.
    pub fn new(config: G::Config, seed: u32) -> Result<Runner<G>, StartError> {
        Runner::with(Session::unrecorded(config, seed).map_err(refused)?)
    }

    /// Starts a recorded session retaining its replay log for deterministic verification.
    pub fn recorded(config: G::Config, seed: u32) -> Result<Runner<G>, StartError> {
        Runner::with(
            Session::new(config, seed, u32::MAX).map_err(|e| StartError::Config(e.to_string()))?,
        )
    }

    fn with(session: Session<G>) -> Result<Runner<G>, StartError> {
        let pace = Pace::new(G::TICK_RATE).ok_or(StartError::TickRate(G::TICK_RATE))?;
        Ok(Runner {
            session,
            pace,
            pad: Pad::default(),
            projector: Projector::new(),
            psg: PsgSynth::new(),
            draw_list: DrawList::default(),
            pending_events: Vec::new(),
            fresh: true,
        })
    }

    /// Display refresh rate (`60` Hz NTSC).
    pub fn refresh_rate(&self) -> u32 {
        self.pace.refresh_rate()
    }

    /// Underlying deterministic [`Session<G>`].
    pub fn session(&self) -> &Session<G> {
        &self.session
    }

    /// Most recently projected Mode-4 [`VdpFrame`].
    pub fn vdp_frame(&self) -> &VdpFrame {
        self.projector.frame()
    }

    /// Runs one refresh against a [`Device`] (used by desktop/headless [`Pretend`](crate::Pretend) tests).
    pub fn frame(&mut self, device: &mut dyn Device) -> bool {
        let (p1, p2, console) = device.pads();
        self.pad.read(p1, p2, console);
        let ticks = self.pace.ticks(device.now_micros());
        self.run_ticks(ticks);
        let psg_cmds = self.psg.step(&self.pending_events);
        self.pending_events.clear();
        if !psg_cmds.is_empty() {
            device.psg_write(&psg_cmds);
        }
        let redraw = ticks > 0 || core::mem::take(&mut self.fresh);
        if redraw {
            self.project_current();
            self.projector.frame_mut().psg_cmds = psg_cmds;
            device.show(self.projector.frame());
        } else {
            self.projector.frame_mut().psg_cmds = psg_cmds;
        }
        redraw
    }

    /// Hardware VBlank step called directly by the Z80 cartridge shim (`sms_step(port_dc, port_dd, pause_nmi)`).
    pub fn step_vblank(&mut self, port_dc: u8, port_dd: u8, pause_nmi: bool) -> &VdpFrame {
        self.pad.read_ports(port_dc, port_dd, pause_nmi);
        let ticks = self.pace.vblank_ticks();
        self.run_ticks(ticks);
        let psg_cmds = self.psg.step(&self.pending_events);
        self.pending_events.clear();
        if ticks > 0 || core::mem::take(&mut self.fresh) {
            self.project_current();
        }
        self.projector.frame_mut().psg_cmds = psg_cmds;
        self.projector.frame()
    }

    /// Serializes the current [`VdpFrame`] delta into a fixed-size `ABI_BYTES` slice for the Z80 VBlank uploader.
    pub fn write_abi_delta(&mut self, out: &mut [u8]) {
        write_delta(self.projector.frame(), out);
    }

    fn run_ticks(&mut self, ticks: u32) {
        for _ in 0..ticks {
            let times = G::tick_scale(self.session.state()).clamp(1, 8);
            for _ in 0..times {
                let inputs = self.pad.take();
                self.session.step(&inputs);
                self.pending_events.extend_from_slice(self.session.events());
            }
        }
    }

    fn project_current(&mut self) {
        let shown = G::SCREEN.frame_view();
        let ctx = DrawCtx {
            screen: Some(shown),
            window: Some(WindowView {
                shown,
                safe: shown,
                fold: None,
            }),
            tick: self.session.tick_index(),
            shapes_3d: game::d3::Shapes3d::Missing,
            ..DrawCtx::plain()
        };
        self.draw_list.clear();
        let state = self.session.state();
        G::draw_with(state, &ctx, &mut self.draw_list);
        let view = G::view(state);
        let bg = G::background(state);
        self.projector
            .project(&self.draw_list, G::SCREEN.size, &view, bg);
    }
}

fn refused(error: SessionError) -> StartError {
    StartError::Config(match error {
        SessionError::Config(why) => why,
        other => other.to_string(),
    })
}

/// Lean zero-JSON, zero-replay hardware cartridge runner for `G: Game` on Zilog Z80 `.sms` ROMs.
/// Produces identical gameplay ticks, events, Mode-4 [`VdpFrame`]s, and SN76489 PSG commands to [`Runner<G>`]
/// without linking `serde_json` config DOM serialization or per-tick replay hashing into the Z80 VBlank loop.
pub struct CartridgeRunner<G: Game> {
    state: G::State,
    seed: u32,
    tick: u32,
    pace: Pace,
    pad: Pad,
    projector: Projector,
    psg: PsgSynth,
    draw_list: DrawList,
    pending_events: Vec<Event>,
    fresh: bool,
}

impl<G: Game> CartridgeRunner<G> {
    /// Initializes `G` directly from `config` and `seed` for hardware cartridge execution.
    pub fn new(config: G::Config, seed: u32) -> Result<CartridgeRunner<G>, StartError> {
        let pace = Pace::new(G::TICK_RATE).ok_or(StartError::TickRate(G::TICK_RATE))?;
        let state = G::init(&config, seed).map_err(|e| StartError::Config(e.to_string()))?;
        Ok(CartridgeRunner {
            state,
            seed,
            tick: 0,
            pace,
            pad: Pad::default(),
            projector: Projector::new(),
            psg: PsgSynth::new(),
            draw_list: DrawList::default(),
            pending_events: Vec::new(),
            fresh: true,
        })
    }

    /// Current game state.
    pub fn state(&self) -> &G::State {
        &self.state
    }

    /// Current tick counter.
    pub fn tick_index(&self) -> u32 {
        self.tick
    }

    /// Most recently projected Mode-4 [`VdpFrame`].
    pub fn vdp_frame(&self) -> &VdpFrame {
        self.projector.frame()
    }

    /// Runs one 60 Hz NTSC VBlank step from raw active-low ports `0xDC`/`0xDD` and `0x0066` Pause NMI latch.
    pub fn step_vblank(&mut self, port_dc: u8, port_dd: u8, pause_nmi: bool) -> &VdpFrame {
        self.pad.read_ports(port_dc, port_dd, pause_nmi);
        let ticks = self.pace.vblank_ticks();
        for _ in 0..ticks {
            let times = G::tick_scale(&self.state).clamp(1, 8);
            for _ in 0..times {
                let inputs = self.pad.take().clamped();
                let mut ctx = TickCtx::new(self.seed, self.tick);
                G::tick(&mut self.state, &inputs, &mut ctx);
                self.tick = self.tick.wrapping_add(1);
                self.pending_events.extend_from_slice(ctx.events());
            }
        }
        let psg_cmds = self.psg.step(&self.pending_events);
        self.pending_events.clear();
        if ticks > 0 || core::mem::take(&mut self.fresh) {
            let shown = G::SCREEN.frame_view();
            let ctx = DrawCtx {
                screen: Some(shown),
                window: Some(WindowView {
                    shown,
                    safe: shown,
                    fold: None,
                }),
                tick: self.tick,
                shapes_3d: game::d3::Shapes3d::Missing,
                ..DrawCtx::plain()
            };
            self.draw_list.clear();
            G::draw_with(&self.state, &ctx, &mut self.draw_list);
            let view = G::view(&self.state);
            let bg = G::background(&self.state);
            self.projector
                .project(&self.draw_list, G::SCREEN.size, &view, bg);
        }
        self.projector.frame_mut().psg_cmds = psg_cmds;
        self.projector.frame()
    }

    /// Serializes the current [`VdpFrame`] delta into a fixed-size `ABI_BYTES` slice for the Z80 VBlank uploader.
    pub fn write_abi_delta(&mut self, out: &mut [u8]) {
        write_delta(self.projector.frame(), out);
    }
}
