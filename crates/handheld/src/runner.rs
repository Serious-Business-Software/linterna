//! The loop: one call for each refresh of the display.

use crate::device::{Device, RowSpans};
use crate::pace::Pace;
use crate::pad::Pad;
use crate::sound::{Bank, Feed, Mixer, RATE, Tap, channel};
use crate::store::FileStore;
use alloc::boxed::Box;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use alloc::{format, vec};
use game::save::{DELETE, Draft, LOAD, SAVE, SaveError, SaveGame, SaveStore, Saves, valid_slot};
use game::session::{Session, SessionError};
use game::{Event, Game, Inputs, buttons};
use render_mono::{Frame, Kind, Painter};

/// Why a game cannot run on a handheld.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StartError {
    /// The game has no `Game::ONE_BIT`.
    NotOneBit,
    /// No display rate can follow `Game::TICK_RATE`.
    TickRate(u32),
    /// The game refused its config.
    Config(String),
}

impl core::fmt::Display for StartError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            StartError::NotOneBit => f.write_str("the game does not set Game::ONE_BIT"),
            StartError::TickRate(rate) => write!(
                f,
                "a display of 50 or 30 frames a second cannot follow {rate} ticks a second"
            ),
            StartError::Config(why) => write!(f, "config: {why}"),
        }
    }
}

impl core::error::Error for StartError {}

/// Does what a save event asks of a session.
type Saver<G> = fn(&mut Session<G>, Event, &mut dyn Device) -> Result<Done, String>;

enum Done {
    Now,
    /// The session is another one now.
    Loaded,
    /// A save is left to make while the game plays on.
    Begun(Box<dyn Saving>),
}

/// About how many bytes of a save's document a frame works on, each of its parts going over all of it: a small save is
/// made in the frame that asked for it, and a larger one a part with each frame.
const SAVED: usize = 4096;

/// A save that is being made.
trait Saving {
    /// Does the next part, and gives how many bytes it went over, or `None` when the save is in its file.
    fn go_on(&mut self, device: &mut dyn Device) -> Result<Option<usize>, String>;
}

struct Making<G: SaveGame> {
    slot: &'static str,
    draft: Draft<G>,
    whole: Option<String>,
}

impl<G: SaveGame> Saving for Making<G> {
    fn go_on(&mut self, device: &mut dyn Device) -> Result<Option<usize>, String> {
        let slot = self.slot;
        if let Some(text) = &self.whole {
            let done = FileStore::new(device.files()).write(slot, text);
            return done.map(|()| None).map_err(|why| format!("{slot}: {why}"));
        }
        self.whole = (self.draft.go_on()).map_err(|why| format!("{slot}: {why}"))?;
        Ok(Some(self.draft.size()))
    }
}

struct Sounds {
    bank: Bank,
    mixer: Mixer,
    feed: Feed,
    /// Until the device takes it.
    tap: Option<Tap>,
    buffer: Vec<[i16; 2]>,
}

/// One game running on one [`Device`]. The device is lent to each call, so it is never kept.
pub struct Runner<G: Game> {
    session: Session<G>,
    painter: Painter,
    pace: Pace,
    pad: Pad,
    /// The rows as the display has them, and which of the new ones differ.
    shown: Vec<u8>,
    changed: Vec<bool>,
    /// Show every row, since the display may hold something else.
    fresh: bool,
    started: bool,
    suspended: bool,
    resumed: bool,
    saves: Option<Saver<G>>,
    saving: Option<Box<dyn Saving>>,
    sounds: Option<Sounds>,
    /// What the log has said already.
    lacks: Vec<Kind>,
    unheard: Vec<&'static str>,
}

impl<G: Game> Runner<G> {
    /// A runner at the game's first tick. It keeps no replay, so a long game takes no more memory than a short one.
    pub fn new(config: G::Config, seed: u32) -> Result<Runner<G>, StartError> {
        Runner::with(Session::unrecorded(config, seed).map_err(refused)?)
    }

    /// [`Runner::new`] that keeps a replay ([`Session::record`]) for finding a bug. It grows with every tick, and ends
    /// where a save is loaded.
    pub fn recorded(config: G::Config, seed: u32) -> Result<Runner<G>, StartError> {
        let session = Session::new(config, seed, u32::MAX);
        Runner::with(session.map_err(|e| StartError::Config(e.to_string()))?)
    }

    fn with(session: Session<G>) -> Result<Runner<G>, StartError> {
        let painter = Painter::new::<G>().ok_or(StartError::NotOneBit)?;
        let pace = Pace::new(G::TICK_RATE).ok_or(StartError::TickRate(G::TICK_RATE))?;
        let rows = G::SCREEN.size[1].into();
        Ok(Runner {
            session,
            shown: painter.frame().bytes().to_vec(),
            painter,
            pace,
            pad: Pad::default(),
            changed: vec![false; rows],
            fresh: true,
            started: false,
            suspended: false,
            resumed: false,
            saves: None,
            saving: None,
            sounds: None,
            lacks: Vec::new(),
            unheard: Vec::new(),
        })
    }

    /// Carries out what the game asks with `TickCtx::save_to`, `load_from` and `delete_save`, with [`FileStore`]. A save
    /// is of the state at the end of its tick. It is written as text, checked and put into its file while the game plays
    /// on, a part with each of the next five frames unless it is small, so the game does not stop for it. It is finished
    /// at once before anything else is done with a save and when the system puts the game away. Time that a file takes
    /// beyond a refresh is not played, and neither is a load's.
    pub fn with_saves(mut self) -> Runner<G>
    where
        G: SaveGame + 'static,
    {
        self.saves = Some(keep::<G>);
        self
    }

    /// Plays the game's sounds. They are mixed in [`Runner::frame`], two refreshes ahead, and the device plays them
    /// from [`Runner::tap`].
    pub fn with_sounds(mut self, bank: Bank) -> Runner<G> {
        let ahead = (2 * RATE / self.refresh_rate()) as usize;
        let (feed, tap) = channel(ahead);
        self.sounds = Some(Sounds {
            mixer: bank.mixer(),
            bank,
            feed,
            tap: Some(tap),
            buffer: vec![[0; 2]; ahead],
        });
        self
    }

    /// The end of the sound channel that the device's sound callback empties. There is one, so only the first call
    /// gives it, and none without [`Runner::with_sounds`].
    pub fn tap(&mut self) -> Option<Tap> {
        self.sounds.as_mut()?.tap.take()
    }

    /// How often the display has to refresh, in times a second: 50 or 30.
    pub fn refresh_rate(&self) -> u32 {
        self.pace.refresh_rate()
    }

    /// The game: its state, its tick and, for a [`Runner::recorded`] one, its replay.
    pub fn session(&self) -> &Session<G> {
        &self.session
    }

    /// The last picture.
    pub fn picture(&self) -> &Frame {
        self.painter.frame()
    }

    /// The painter, to read images and fonts before the first frame so that none is slow.
    pub fn painter(&mut self) -> &mut Painter {
        &mut self.painter
    }

    /// One refresh of the display: reads the player, runs the ticks that are due, draws, and shows the rows that
    /// changed. Gives whether any did.
    pub fn frame(&mut self, device: &mut dyn Device) -> bool {
        if self.suspended {
            self.resume();
        }
        self.start(device);
        let crank = device.crank().filter(|_| G::CRANK);
        self.pad.read(device.buttons(), crank);
        let now = device.now_micros();
        let ticks = self.pace.ticks(now);
        'ticks: for _ in 0..ticks {
            // A game may ask for its time to go faster, a night slept through for example.
            let times = G::tick_scale(self.session.state()).clamp(1, 8);
            for _ in 0..times {
                let mut inputs = self.pad.take();
                if core::mem::take(&mut self.resumed) {
                    inputs.players[0].buttons |= buttons::RESUMED;
                }
                if self.tick(&inputs, device) {
                    break 'ticks;
                }
            }
        }
        if let Some(sounds) = &mut self.sounds {
            let next = &mut sounds.buffer[..sounds.feed.space()];
            sounds.mixer.mix(next);
            sounds.feed.push(next);
        }
        let shown = (ticks > 0 || self.fresh) && self.draw(device);
        self.save(device, SAVED);
        shown
    }

    /// Goes on with a save that was begun, for about `bytes` of work.
    fn save(&mut self, device: &mut dyn Device, bytes: usize) {
        let (start, mut left) = (device.now_micros(), bytes);
        while let Some(saving) = self.saving.as_mut().filter(|_| left > 0) {
            match saving.go_on(device) {
                Ok(Some(done)) => left = left.saturating_sub(done.max(1)),
                Ok(None) => self.saving = None,
                Err(why) => {
                    self.saving = None;
                    device.log(&format!("handheld: {SAVE}: {why}"));
                }
            }
        }
        let now = device.now_micros();
        if now.saturating_sub(start) > 1_000_000 / u64::from(self.refresh_rate()) {
            self.pace.drop_until(now);
        }
    }

    /// The system puts the game away, for its menu, a locked screen or for good. The game gets one tick that says so
    /// (`buttons::BACKGROUNDED`), as on a phone, and what that tick saves is saved. Safe to call twice.
    pub fn suspend(&mut self, device: &mut dyn Device) {
        if self.suspended {
            return;
        }
        self.start(device);
        self.pad.let_go();
        let mut inputs = Inputs::default();
        inputs.players[0].buttons = buttons::BACKGROUNDED;
        self.tick(&inputs, device);
        self.save(device, usize::MAX);
        self.suspended = true;
    }

    /// The game is back. Its next tick says so (`buttons::RESUMED`), the time in between is dropped, and every row is
    /// shown. [`Runner::frame`] does this by itself after a `suspend`.
    pub fn resume(&mut self) {
        self.pad.let_go();
        self.pace.skip();
        self.resumed = core::mem::take(&mut self.suspended) || self.resumed;
        self.fresh = true;
    }

    /// Once, before anything else.
    fn start(&mut self, device: &mut dyn Device) {
        if core::mem::replace(&mut self.started, true) {
            return;
        }
        if G::LAUNCH_CONTEXT {
            device.log("handheld: the launch context and the profile are not carried here");
        }
        for lack in self.sounds.iter().flat_map(|sounds| sounds.bank.lacks()) {
            device.log(&format!("sound: {lack}"));
        }
        if self.saves.is_some()
            && let Err(why) = FileStore::new(device.files()).tidy()
        {
            device.log(&format!("handheld: files: {why}"));
        }
    }

    /// Gives whether the game is another one now, because a save was loaded.
    fn tick(&mut self, inputs: &Inputs, device: &mut dyn Device) -> bool {
        self.session.step(inputs);
        let mut at = 0;
        while let Some(&event) = self.session.events().get(at) {
            at += 1;
            if let Some(sounds) = &mut self.sounds {
                sounds.bank.hear(event.kind, &mut sounds.mixer);
            }
            match self.saves {
                Some(saves) if [SAVE, LOAD, DELETE].contains(&event.kind) => {
                    self.save(device, usize::MAX);
                    let done = saves(&mut self.session, event, device);
                    if event.kind != SAVE {
                        self.pace.drop_until(device.now_micros());
                    }
                    match done {
                        Ok(Done::Loaded) => return true,
                        Ok(Done::Begun(saving)) => self.saving = Some(saving),
                        Ok(Done::Now) => {}
                        Err(why) => device.log(&format!("handheld: {}: {why}", event.kind)),
                    }
                }
                _ => self.event(event, device),
            }
        }
        false
    }

    /// What the game asks its host for, and no handheld gives, is said once for each kind.
    fn event(&mut self, event: Event, device: &mut dyn Device) {
        let kind = event.kind;
        let asks = kind.starts_with(game::signal::ASK)
            || kind.starts_with("launch.")
            || [
                SAVE,
                LOAD,
                DELETE,
                game::haptics::HAPTIC,
                game::haptics::RUMBLE,
                game::progress::UNLOCK,
                game::progress::PROGRESS,
                game::progress::ADD_PROGRESS,
                game::progress::SCORE,
            ]
            .contains(&kind);
        if asks && !self.unheard.contains(&kind) {
            self.unheard.push(kind);
            device.log(&format!("handheld: `{kind}` is not carried here"));
        }
    }

    fn draw(&mut self, device: &mut dyn Device) -> bool {
        let tick = self.session.tick_index();
        self.painter.draw::<G>(self.session.state(), tick);
        for (kind, _) in self.painter.report().found() {
            if !self.lacks.contains(&kind) {
                self.lacks.push(kind);
                device.log(&format!("one-bit picture: {}", kind.message()));
            }
        }
        let frame = self.painter.frame();
        let fresh = core::mem::take(&mut self.fresh);
        let (old, new) = (
            self.shown.chunks_exact_mut(frame.stride()),
            frame.bytes().chunks_exact(frame.stride()),
        );
        for (changed, (old, new)) in self.changed.iter_mut().zip(old.zip(new)) {
            *changed = fresh || differs(old, new);
            if *changed {
                old.copy_from_slice(new);
            }
        }
        let any = self.changed.contains(&true);
        if any {
            device.show(frame, RowSpans::new(&self.changed));
        }
        any
    }
}

/// Whether two rows differ, four bytes at a time: a comparison for any length looks at each byte by itself on a small
/// processor.
fn differs(old: &[u8], new: &[u8]) -> bool {
    let (old, new) = (old.as_chunks::<4>().0, new.as_chunks::<4>().0);
    let word = |bytes: &[u8; 4]| u32::from_ne_bytes(*bytes);
    old.iter().zip(new).any(|(old, new)| word(old) != word(new))
}

fn keep<G: SaveGame + 'static>(
    session: &mut Session<G>,
    event: Event,
    device: &mut dyn Device,
) -> Result<Done, String> {
    let slot = G::SLOTS.get(event.id as usize);
    let slot = *slot.ok_or_else(|| format!("the game has no slot {}", event.id))?;
    if event.kind == SAVE {
        if !valid_slot(slot) {
            return Err(format!("{slot}: {}", SaveError::BadSlotName));
        }
        let draft = Draft::new(session, device.unix_millis());
        let whole = None;
        return Ok(Done::Begun(Box::new(Making { slot, draft, whole })));
    }
    let mut saves = Saves::<G, _>::new(FileStore::new(device.files()));
    let done = match event.kind {
        LOAD => saves.load(slot, u32::MAX).map(|mut loaded| {
            loaded.stop_recording();
            *session = loaded;
            Done::Loaded
        }),
        _ => saves.delete(slot).map(|_| Done::Now),
    };
    done.map_err(|why| format!("{slot}: {why}"))
}

fn refused(error: SessionError) -> StartError {
    StartError::Config(match error {
        SessionError::Config(why) => why,
        other => other.to_string(),
    })
}
