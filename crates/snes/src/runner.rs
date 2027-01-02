//! Main loop connecting any [`game::Game`] to Super NES pacing, joypads, S-PPU Mode 1, SPC700 audio, and SRAM.

use crate::audio::{SoundTable, SpcCommand};
use crate::device::Device;
use crate::pace::Pace;
use crate::pad::Pad;
use crate::ppu::{PpuFrame, Projector};
use crate::sram::{Sram, SramStore};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use game::d3::Shapes3d;
use game::progress::DrawCtx;
use game::save::{DELETE, LOAD, SAVE, SaveError, SaveGame, Saves, valid_slot};
use game::session::{Session, SessionError};
use game::{DrawList, Event, Game, Inputs, WindowView, buttons};

/// Reason a game could not be started on the Super NES runtime.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StartError {
    /// `Game::TICK_RATE` cannot be paced evenly by the 60 Hz NTSC Super NES VBlank.
    TickRate(u32),
    /// `Game::init` rejected its configuration.
    Config(String),
}

impl core::fmt::Display for StartError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            StartError::TickRate(rate) => write!(
                f,
                "a 60 Hz NTSC Super NES display cannot evenly pace {rate} ticks per second"
            ),
            StartError::Config(why) => write!(f, "config: {why}"),
        }
    }
}

impl core::error::Error for StartError {}

/// The most ticks that one call of [`Runner::step_vblank`] runs. A game that needs more runs slower.
pub const MOST_TICKS: u32 = 4;

type Saver<G> = fn(&mut Session<G>, Event, &mut Sram, u64) -> Result<bool, String>;

/// Drives one [`Game`] on either a [`Device`] or bare-metal 65C816 VBlank interrupts.
pub struct Runner<G: Game> {
    session: Session<G>,
    projector: Projector,
    draw_list: DrawList,
    pace: Pace,
    pad: Pad,
    /// What the pads say in the tick that runs, kept because it is large to make for each one.
    inputs: Inputs,
    sounds: SoundTable,
    pending_audio: Vec<SpcCommand>,
    saves: Option<Saver<G>>,
    bare_sram: Sram,
    /// The last step changed `bare_sram`.
    saved: bool,
    fresh: bool,
    suspended: bool,
    resumed: bool,
}

impl<G: Game> Runner<G> {
    /// Creates an unrecorded SNES runner at tick 0 so memory usage stays constant over hours of play.
    pub fn new(config: G::Config, seed: u32) -> Result<Runner<G>, StartError> {
        Runner::with_session(Session::unrecorded(config, seed).map_err(refused)?)
    }

    /// Creates a recorded SNES runner keeping a full replay for test verification.
    pub fn recorded(config: G::Config, seed: u32) -> Result<Runner<G>, StartError> {
        let session =
            Session::new(config, seed, u32::MAX).map_err(|e| StartError::Config(e.to_string()))?;
        Runner::with_session(session)
    }

    fn with_session(session: Session<G>) -> Result<Runner<G>, StartError> {
        let pace = Pace::new(G::TICK_RATE).ok_or(StartError::TickRate(G::TICK_RATE))?;
        let mut runner = Runner {
            session,
            projector: Projector::new(G::SCREEN.size),
            draw_list: DrawList::default(),
            pace,
            pad: Pad::default(),
            inputs: Inputs::default(),
            sounds: SoundTable::new(),
            pending_audio: Vec::new(),
            saves: None,
            bare_sram: Sram::default(),
            saved: false,
            fresh: true,
            suspended: false,
            resumed: false,
        };
        runner.project_current();
        runner.projector.frame_mut().list_changes();
        Ok(runner)
    }

    /// Enables battery-backed SRAM persistence for `TickCtx::save_to`, `load_from`, and `delete_save`.
    pub fn with_saves(mut self) -> Runner<G>
    where
        G: SaveGame + 'static,
    {
        self.saves = Some(handle_save::<G>);
        self
    }

    /// Configures custom SPC700 BRR instrument patches for game events.
    pub fn with_sounds(mut self, sounds: SoundTable) -> Runner<G> {
        self.sounds = sounds;
        self
    }

    pub fn refresh_rate(&self) -> u32 {
        self.pace.refresh_rate()
    }

    pub fn session(&self) -> &Session<G> {
        &self.session
    }

    pub fn ppu_frame(&self) -> &PpuFrame {
        self.projector.frame()
    }

    /// Where the block is that tells the cartridge what to send, as [`PpuFrame::show_block`] gives it.
    pub fn show_block_ptr(&self) -> *const u8 {
        self.projector.frame().show_block().as_ptr()
    }

    pub fn sram(&self) -> &Sram {
        &self.bare_sram
    }

    pub fn sram_mut(&mut self) -> &mut Sram {
        &mut self.bare_sram
    }

    /// Runs one display refresh against `device`: reads joypads, steps due simulation ticks, projects Mode 1 PPU
    /// structures, delivers SPC700 sound commands, and updates `device`.
    pub fn frame(&mut self, device: &mut dyn Device) -> bool {
        if self.suspended {
            self.resume();
        }
        self.pad.read(device.joypads());
        let now = device.now_micros();
        let ticks = self.pace.ticks(now);
        self.pending_audio.clear();

        'ticks: for _ in 0..ticks {
            let scale = G::tick_scale(self.session.state()).clamp(1, 8);
            for _ in 0..scale {
                let mut inputs = self.pad.take();
                if core::mem::take(&mut self.resumed) {
                    inputs.players[0].buttons |= buttons::RESUMED;
                }
                let date = device.unix_millis();
                if self.step_one_with_device(&inputs, device, date) {
                    break 'ticks;
                }
            }
        }

        if !self.pending_audio.is_empty() {
            device.play_audio(&self.pending_audio);
        }

        let drew = ticks > 0 || core::mem::take(&mut self.fresh);
        if drew {
            self.project_current();
            self.projector
                .frame_mut()
                .set_spc_commands(&self.pending_audio);
            device.show(self.projector.frame());
        }
        drew
    }

    /// What a cartridge calls in its main loop, with the words of both pads and how many refreshes of the display have
    /// passed since the last call. Runs the ticks that are due, at most [`MOST_TICKS`] of them, and draws once, so a
    /// game whose picture takes longer than a refresh still runs at its speed. Returns how many ticks ran.
    pub fn step_vblank(&mut self, pad1_raw: u32, pad2_raw: u32, refreshes: u32) -> u32 {
        self.pad.read_raw([pad1_raw as u16, pad2_raw as u16]);
        let mut due = 0;
        for _ in 0..refreshes.clamp(1, MOST_TICKS) {
            due += self.pace.vblank_ticks();
        }
        self.pending_audio.clear();
        self.saved = false;
        let mut ran = 0u32;
        'ticks: for _ in 0..due.min(MOST_TICKS) {
            let scale = G::tick_scale(self.session.state()).clamp(1, 8);
            for _ in 0..scale {
                self.pad.take_into(&mut self.inputs);
                ran += 1;
                if self.step_one_bare() {
                    break 'ticks;
                }
            }
        }

        if ran > 0 || core::mem::take(&mut self.fresh) {
            self.project_current();
        }
        let frame = self.projector.frame_mut();
        frame.set_spc_commands(&self.pending_audio);
        frame.set_save(self.saved);
        frame.list_changes();
        ran
    }

    pub fn suspend(&mut self, device: &mut dyn Device) {
        if self.suspended {
            return;
        }
        self.pad.let_go();
        let mut inputs = Inputs::default();
        inputs.players[0].buttons = buttons::BACKGROUNDED;
        let date = device.unix_millis();
        self.step_one_with_device(&inputs, device, date);
        self.suspended = true;
    }

    pub fn resume(&mut self) {
        self.pad.let_go();
        self.pace.skip();
        self.resumed = core::mem::take(&mut self.suspended) || self.resumed;
        self.fresh = true;
    }

    fn step_one_with_device(
        &mut self,
        inputs: &Inputs,
        device: &mut dyn Device,
        unix_ms: u64,
    ) -> bool {
        self.session.step(inputs);
        let mut at = 0;
        while let Some(&event) = self.session.events().get(at) {
            at += 1;
            if let Some(cmd) = self.sounds.synthesize(event) {
                self.pending_audio.push(cmd);
            }
            if let Some(saver) = self.saves
                && [SAVE, LOAD, DELETE].contains(&event.kind)
            {
                match saver(&mut self.session, event, device.sram(), unix_ms) {
                    Ok(true) => {
                        self.pace.drop_until(device.now_micros());
                        return true;
                    }
                    Ok(false) => {}
                    Err(why) => device.log(&format!("snes: {}: {why}", event.kind)),
                }
            }
        }
        false
    }

    fn step_one_bare(&mut self) -> bool {
        self.session.advance(&self.inputs);
        let mut at = 0;
        while let Some(&event) = self.session.events().get(at) {
            at += 1;
            if let Some(cmd) = self.sounds.synthesize(event) {
                self.pending_audio.push(cmd);
            }
            if let Some(saver) = self.saves
                && [SAVE, LOAD, DELETE].contains(&event.kind)
            {
                let loaded = saver(&mut self.session, event, &mut self.bare_sram, 0);
                self.saved |= self.bare_sram.is_dirty();
                self.bare_sram.clear_dirty();
                if loaded == Ok(true) {
                    return true;
                }
            }
        }
        false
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
            shapes_3d: Shapes3d::Missing,
            ..DrawCtx::plain()
        };
        self.draw_list.clear();
        let state = self.session.state();
        G::draw_with(state, &ctx, &mut self.draw_list);
        let view = G::view(state);
        let bg = G::background(state);
        self.projector.project(&self.draw_list, &view, bg);
    }
}

fn handle_save<G: SaveGame + 'static>(
    session: &mut Session<G>,
    event: Event,
    sram: &mut Sram,
    unix_ms: u64,
) -> Result<bool, String> {
    let slot = *G::SLOTS
        .get(event.id as usize)
        .ok_or_else(|| format!("the game has no save slot {}", event.id))?;
    if !valid_slot(slot) {
        return Err(format!("{slot}: {}", SaveError::BadSlotName));
    }
    let mut saves = Saves::<G, _>::new(SramStore::new(sram));
    match event.kind {
        SAVE => saves
            .save(slot, session, unix_ms)
            .map(|_| false)
            .map_err(|e| format!("{slot}: {e}")),
        LOAD => saves
            .load(slot, u32::MAX)
            .map(|mut loaded| {
                loaded.stop_recording();
                *session = loaded;
                true
            })
            .map_err(|e| format!("{slot}: {e}")),
        _ => saves
            .delete(slot)
            .map(|_| false)
            .map_err(|e| format!("{slot}: {e}")),
    }
}

fn refused(error: SessionError) -> StartError {
    StartError::Config(match error {
        SessionError::Config(why) => why,
        other => other.to_string(),
    })
}
