//! Portable Game Boy frame runner driving any [`game::Game`], projecting PPU + APU state,
//! and optionally persisting [`game::save::SaveGame`] slots into battery-backed SRAM.

use crate::apu::ApuState;
use crate::device::{Buttons, Device};
use crate::pace::Pace;
use crate::pad::Pad;
use crate::ppu::{PpuState, project_draw_list_with_screen};
use crate::saves::{self, SaveBank, SaveFault};
use crate::store::SramStore;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use game::d3::Shapes3d;
use game::progress::DrawCtx;
use game::save::{DELETE, LOAD, SAVE, SaveError, SaveGame, Saves, valid_slot};
use game::session::{Session, SessionError};
use game::{DrawList, Event, Game, Inputs, TickCtx, WindowView, buttons};

/// Errors preventing a [`Game`] from starting on the Game Boy runner.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StartError {
    /// `Game::TICK_RATE` does not align cleanly with the 60 Hz DMG VBlank refresh.
    TickRate(u32),
    /// `Game::init` rejected the supplied configuration.
    Config(String),
}

impl core::fmt::Display for StartError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            StartError::TickRate(rate) => write!(
                f,
                "60 Hz Game Boy VBlank cannot pace {rate} ticks per second"
            ),
            StartError::Config(why) => write!(f, "config: {why}"),
        }
    }
}

impl core::error::Error for StartError {}

type SaverFn<G> = fn(&mut Session<G>, Event, &mut dyn Device) -> Result<bool, String>;

/// Construct the plain [`DrawCtx`] seen by `Game::draw_with` on a Game Boy host.
pub fn draw_ctx<G: Game>(tick: u32) -> DrawCtx<'static> {
    let shown = G::SCREEN.frame_view();
    DrawCtx {
        screen: Some(shown),
        window: Some(WindowView {
            shown,
            safe: shown,
            fold: None,
        }),
        tick,
        shapes_3d: Shapes3d::Missing,
        ..DrawCtx::plain()
    }
}

/// Drives one [`Game`] instance across 60 Hz Game Boy VBlanks.
pub struct Runner<G: Game> {
    session: Session<G>,
    pace: Pace,
    pad: Pad,
    list: DrawList,
    ppu: PpuState,
    frame_events: Vec<Event>,
    saves: Option<SaverFn<G>>,
    suspended: bool,
    resumed: bool,
    vblank_counter: u32,
    prev_raw_buttons: u8,
    abi_tiles_gen: u8,
}

impl<G: Game> Runner<G> {
    /// Starts an unrecorded runner so memory usage remains constant regardless of play duration.
    pub fn new(config: G::Config, seed: u32) -> Result<Runner<G>, StartError> {
        let session = Session::unrecorded(config, seed).map_err(map_session_err)?;
        Self::from_session(session)
    }

    /// Starts a recorded runner keeping full replay history for tests and debugging.
    pub fn recorded(config: G::Config, seed: u32) -> Result<Runner<G>, StartError> {
        let session =
            Session::new(config, seed, u32::MAX).map_err(|e| StartError::Config(e.to_string()))?;
        Self::from_session(session)
    }

    fn from_session(session: Session<G>) -> Result<Runner<G>, StartError> {
        let pace = Pace::new(G::TICK_RATE).ok_or(StartError::TickRate(G::TICK_RATE))?;
        Ok(Runner {
            session,
            pace,
            pad: Pad::default(),
            list: DrawList::default(),
            ppu: PpuState::new(),
            frame_events: Vec::new(),
            saves: None,
            suspended: false,
            resumed: false,
            vblank_counter: 0,
            prev_raw_buttons: 0,
            abi_tiles_gen: 0,
        })
    }

    /// Enables battery-backed SRAM persistence for games implementing [`SaveGame`].
    pub fn with_saves(mut self) -> Runner<G>
    where
        G: SaveGame + 'static,
    {
        self.saves = Some(handle_save_event::<G>);
        self
    }

    /// Underlying deterministic game session.
    pub fn session(&self) -> &Session<G> {
        &self.session
    }

    /// Latest projected DMG PPU + APU frame state.
    pub fn ppu(&self) -> &PpuState {
        &self.ppu
    }

    /// Display refresh rate in Hz (`60`).
    pub fn refresh_rate(&self) -> u32 {
        self.pace.refresh_rate()
    }

    /// Steps one display refresh against `device` and presents the updated [`PpuState`].
    pub fn frame(&mut self, device: &mut dyn Device) -> bool {
        if self.suspended {
            self.resume();
        }
        self.pad.read(device.buttons());
        let now = device.now_micros();
        let due = self.pace.ticks(now);
        self.frame_events.clear();

        'outer: for _ in 0..due {
            let scale = G::tick_scale(self.session.state()).clamp(1, 8);
            for _ in 0..scale {
                let mut inputs = self.pad.take();
                if core::mem::take(&mut self.resumed) {
                    inputs.players[0].buttons |= buttons::RESUMED;
                }
                if self.run_single_tick(&inputs, Some(device)) {
                    break 'outer;
                }
            }
        }

        if due > 0 {
            self.project_current_frame();
            device.present(&self.ppu);
            true
        } else {
            false
        }
    }

    /// Direct bare-metal 60 Hz VBlank step used by the AOT-compiled Wasm/SM83 cartridge shim:
    /// requires no [`Device`] or JSON machinery, keeping the compiled SM83 ROM lean and fast.
    pub fn vblank_step(&mut self, held_buttons: u8, abi_out: &mut [u8]) {
        let newly_pressed = held_buttons & !self.prev_raw_buttons;
        self.prev_raw_buttons = held_buttons;
        self.pad.read(Buttons {
            held: held_buttons,
            pressed: newly_pressed,
        });

        let rate = self.pace.tick_rate();
        let ticks = if rate == 120 {
            2
        } else {
            let stride = (60 / rate).max(1);
            let run = self.vblank_counter.is_multiple_of(stride);
            u32::from(run)
        };
        self.vblank_counter = self.vblank_counter.wrapping_add(1);

        self.frame_events.clear();
        for _ in 0..ticks {
            let scale = G::tick_scale(self.session.state()).clamp(1, 8);
            for _ in 0..scale {
                let inputs = self.pad.take();
                self.session.step(&inputs);
                self.frame_events.extend_from_slice(self.session.events());
            }
        }
        if ticks > 0 || self.vblank_counter == 1 {
            self.project_current_frame();
        } else {
            self.ppu.apu = ApuState::default();
        }
        self.ppu.write_abi_delta(&mut self.abi_tiles_gen, abi_out);
    }

    /// Delivers a `BACKGROUNDED` tick and flushes any requested SRAM save.
    pub fn suspend(&mut self, device: &mut dyn Device) {
        if self.suspended {
            return;
        }
        self.pad.let_go();
        let mut inputs = Inputs::default();
        inputs.players[0].buttons = buttons::BACKGROUNDED;
        self.frame_events.clear();
        self.run_single_tick(&inputs, Some(device));
        self.suspended = true;
    }

    /// Marks the runner ready to deliver `RESUMED` on the next active tick.
    pub fn resume(&mut self) {
        self.pad.let_go();
        self.pace.skip();
        self.resumed = core::mem::take(&mut self.suspended) || self.resumed;
    }

    fn run_single_tick(&mut self, inputs: &Inputs, device: Option<&mut dyn Device>) -> bool {
        self.session.step(inputs);
        let emitted: Vec<Event> = self.session.events().to_vec();
        self.frame_events.extend_from_slice(&emitted);

        if let (Some(saver), Some(dev)) = (self.saves, device) {
            for ev in emitted {
                if [SAVE, LOAD, DELETE].contains(&ev.kind) {
                    match saver(&mut self.session, ev, dev) {
                        Ok(true) => {
                            self.pace.drop_until(dev.now_micros());
                            return true;
                        }
                        Ok(false) => {}
                        Err(why) => dev.log(&format!("gameboy: {}: {why}", ev.kind)),
                    }
                }
            }
        }
        false
    }

    fn project_current_frame(&mut self) {
        let tick = self.session.tick_index();
        let ctx = draw_ctx::<G>(tick);
        self.list.clear();
        G::draw_with(self.session.state(), &ctx, &mut self.list);
        project_draw_list_with_screen(
            &self.list,
            G::SCREEN.size,
            G::view(self.session.state()),
            G::background(self.session.state()),
            &mut self.ppu,
        );
        self.ppu.apu = ApuState::from_events(&self.frame_events);
    }
}

fn handle_save_event<G: SaveGame + 'static>(
    session: &mut Session<G>,
    event: Event,
    device: &mut dyn Device,
) -> Result<bool, String> {
    let slot = *G::SLOTS
        .get(event.id as usize)
        .ok_or_else(|| format!("unknown save slot index {}", event.id))?;
    if !valid_slot(slot) {
        return Err(format!("{slot}: {}", SaveError::BadSlotName));
    }
    let unix_ms = device.unix_millis();
    let mut saves = Saves::<G, _>::new(SramStore::new(device.sram()));
    match event.kind {
        SAVE => {
            saves
                .save(slot, session, unix_ms)
                .map_err(|e| format!("{slot}: {e}"))?;
            Ok(false)
        }
        LOAD => {
            let mut loaded = saves
                .load(slot, u32::MAX)
                .map_err(|e| format!("{slot}: {e}"))?;
            loaded.stop_recording();
            *session = loaded;
            Ok(true)
        }
        DELETE => {
            saves.delete(slot).map_err(|e| format!("{slot}: {e}"))?;
            Ok(false)
        }
        _ => Ok(false),
    }
}

fn map_session_err(err: SessionError) -> StartError {
    StartError::Config(match err {
        SessionError::Config(why) => why,
        other => other.to_string(),
    })
}

type CartridgeSaver<G> =
    fn(&mut CartridgeRunner<G>, Event, &mut SaveBank) -> Result<bool, SaveFault>;

/// Drives [`Game::init`], [`Game::tick`] and [`Game::draw_with`] on a cartridge, without the JSON, hashing and widget
/// tree of a `Session`. Its ticks are the same.
pub struct CartridgeRunner<G: Game> {
    pub(crate) state: G::State,
    pub(crate) seed: u32,
    pub(crate) tick: u32,
    saver: Option<CartridgeSaver<G>>,
    save_fault: Option<SaveFault>,
    tick_rate: u32,
    pad: Pad,
    list: DrawList,
    ppu: PpuState,
    frame_events: Vec<Event>,
    vblank_counter: u32,
    prev_raw_buttons: u8,
    abi_tiles_gen: u8,
}

impl<G: Game> CartridgeRunner<G> {
    pub fn new(config: G::Config, seed: u32) -> Result<CartridgeRunner<G>, StartError> {
        let pace = Pace::new(G::TICK_RATE).ok_or(StartError::TickRate(G::TICK_RATE))?;
        let state = G::init(&config, seed).map_err(|e| StartError::Config(e.to_string()))?;
        Ok(CartridgeRunner {
            state,
            seed,
            tick: 0,
            saver: None,
            save_fault: None,
            tick_rate: pace.tick_rate(),
            pad: Pad::default(),
            list: DrawList::default(),
            ppu: PpuState::new(),
            frame_events: Vec::new(),
            vblank_counter: 0,
            prev_raw_buttons: 0,
            abi_tiles_gen: 0,
        })
    }

    /// Lets the game save, load and delete its slots in the bank given to [`CartridgeRunner::vblank_step_saving`].
    pub fn with_saves(mut self) -> CartridgeRunner<G>
    where
        G: SaveGame,
    {
        self.saver = Some(saves::handle::<G>);
        self
    }

    /// Why the last save event did nothing, `None` when it worked.
    pub fn save_fault(&self) -> Option<SaveFault> {
        self.save_fault
    }

    pub fn state(&self) -> &G::State {
        &self.state
    }

    pub fn tick_index(&self) -> u32 {
        self.tick
    }

    /// Runs one 60 Hz VBlank refresh and writes the `ABI_BYTES` wire snapshot into `abi_out`.
    pub fn vblank_step(&mut self, held_buttons: u8, abi_out: &mut [u8]) {
        self.step(held_buttons, abi_out, None);
    }

    /// [`CartridgeRunner::vblank_step`] for a game [with saves](CartridgeRunner::with_saves), which are in `bank`.
    pub fn vblank_step_saving(
        &mut self,
        held_buttons: u8,
        abi_out: &mut [u8],
        bank: &mut SaveBank,
    ) {
        self.step(held_buttons, abi_out, Some(bank));
    }

    /// Acts on the save events of a tick. Returns whether one of them replaced the state.
    fn save_or_load(&mut self, events: &[Event], bank: &mut SaveBank) -> bool {
        let Some(saver) = self.saver else {
            return false;
        };
        for &event in events {
            if [SAVE, LOAD, DELETE].contains(&event.kind) {
                let done = saver(self, event, bank);
                self.save_fault = done.err();
                if done == Ok(true) {
                    return true;
                }
            }
        }
        false
    }

    fn step(&mut self, held_buttons: u8, abi_out: &mut [u8], mut bank: Option<&mut SaveBank>) {
        let newly_pressed = held_buttons & !self.prev_raw_buttons;
        self.prev_raw_buttons = held_buttons;
        self.pad.read(Buttons {
            held: held_buttons,
            pressed: newly_pressed,
        });

        let ticks = if self.tick_rate == 120 {
            2
        } else {
            let stride = (60 / self.tick_rate).max(1);
            u32::from(self.vblank_counter.is_multiple_of(stride))
        };
        self.vblank_counter = self.vblank_counter.wrapping_add(1);

        self.frame_events.clear();
        'ticks: for _ in 0..ticks {
            let scale = G::tick_scale(&self.state).clamp(1, 8);
            for _ in 0..scale {
                let inputs = self.pad.take().clamped();
                let mut ctx = TickCtx::new(self.seed, self.tick);
                G::tick(&mut self.state, &inputs, &mut ctx);
                self.tick = self.tick.wrapping_add(1);
                self.frame_events.extend_from_slice(ctx.events());
                if let Some(bank) = bank.as_deref_mut()
                    && self.save_or_load(ctx.events(), bank)
                {
                    break 'ticks;
                }
            }
        }
        if ticks > 0 || self.vblank_counter == 1 {
            let ctx = draw_ctx::<G>(self.tick);
            self.list.clear();
            G::draw_with(&self.state, &ctx, &mut self.list);
            project_draw_list_with_screen(
                &self.list,
                G::SCREEN.size,
                G::view(&self.state),
                G::background(&self.state),
                &mut self.ppu,
            );
            self.ppu.apu = ApuState::from_events(&self.frame_events);
        } else {
            self.ppu.apu = ApuState::default();
        }
        self.ppu.write_abi_delta(&mut self.abi_tiles_gen, abi_out);
    }
}
