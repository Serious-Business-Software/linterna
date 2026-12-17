//! Development rewind and branch (`docs/superpowers/specs/2026-12-17-moment-links-and-rewind-design.md`, part 2):
//! F6 pauses and opens a scrub bar over the last [`WINDOW_SECONDS`] of play, the arrows move through it (a second
//! at a time with Shift), and F6 or Enter resumes from the cursor, so live input replaces the old future: a branch.
//! The old future plays on beside it as a ghost session. Everything goes through `Session::seek`, so a branch is
//! exactly a fresh run with the same inputs. Runners create a controller only when [`AVAILABLE`].

use crate::input::KeyCode;
use crate::launch::{HostClock, LiveSession, ProfileStore};
use fixed::StateHash;
use game::session::{Session, SessionError};
use game::{Game, Inputs};

/// Whether this build has rewind: debug builds, or the `rewind` feature (the browser build is always optimized).
pub const AVAILABLE: bool = cfg!(any(debug_assertions, feature = "rewind"));
/// Opens and closes the scrub bar.
pub const REWIND_KEY: KeyCode = KeyCode::F6;
/// How far back the bar reaches.
pub const WINDOW_SECONDS: u32 = 30;

/// The scrub bar while it is open: the window's first tick, the cursor, the tick play stopped at, and the session
/// as it was then (the old future, kept for the ghost).
struct Scrub<G: Game> {
    first: u32,
    cursor: u32,
    end: u32,
    before: Session<G>,
}

/// The old future after a branch: its session and the inputs it still has to play.
struct Ghost<G: Game> {
    session: Session<G>,
    inputs: Vec<Inputs>,
    next: usize,
}

/// A runner's rewind controller.
pub struct Rewind<G: Game> {
    scrub: Option<Scrub<G>>,
    ghost: Option<Ghost<G>>,
    shift: [bool; 2],
    key_held: bool,
}

impl<G: Game> Default for Rewind<G> {
    fn default() -> Self {
        Rewind::new()
    }
}

impl<G: Game> Rewind<G> {
    pub fn new() -> Rewind<G> {
        Rewind {
            scrub: None,
            ghost: None,
            shift: [false; 2],
            key_held: false,
        }
    }

    /// Whether the bar is open; the runner runs no tick meanwhile.
    pub fn is_scrubbing(&self) -> bool {
        self.scrub.is_some()
    }

    /// `[first, cursor, end]` ticks of the open bar.
    pub fn bar(&self) -> Option<[u32; 3]> {
        self.scrub.as_ref().map(|s| [s.first, s.cursor, s.end])
    }

    /// The old future's session after a branch, until it reaches the tick the old run stopped at.
    pub fn ghost(&self) -> Option<&Session<G>> {
        self.ghost.as_ref().map(|g| &g.session)
    }

    /// Pauses at the current tick and opens the bar.
    pub fn open<S: ProfileStore, C: HostClock>(&mut self, live: &LiveSession<G, S, C>) {
        let session = live.session();
        let end = session.tick_index();
        let window = WINDOW_SECONDS.saturating_mul(G::TICK_RATE.max(1));
        let first = end.saturating_sub(window).max(session.start_tick());
        self.ghost = None;
        self.scrub = Some(Scrub {
            first,
            cursor: end,
            end,
            before: session.clone(),
        });
    }

    /// Moves the cursor to `tick`, clamped to the window, and the session with it.
    pub fn seek<S: ProfileStore, C: HostClock>(
        &mut self,
        live: &mut LiveSession<G, S, C>,
        tick: u32,
    ) -> Result<StateHash, SessionError> {
        let Some(scrub) = self.scrub.as_mut() else {
            return Ok(live.session().hash());
        };
        let tick = tick.clamp(scrub.first, scrub.end);
        let hash = live.seek(tick)?;
        scrub.cursor = tick;
        Ok(hash)
    }

    /// Closes the bar. Play goes on from the cursor; if that is before the old end, the old future becomes the ghost.
    pub fn resume(&mut self) {
        let Some(scrub) = self.scrub.take() else {
            return;
        };
        if scrub.cursor >= scrub.end {
            return;
        }
        let mut session = scrub.before;
        let start = session.start_tick();
        let range = (scrub.cursor - start) as usize..(scrub.end - start) as usize;
        let inputs = session.recorded_inputs()[range].to_vec();
        if session.seek(scrub.cursor).is_ok() {
            self.ghost = Some(Ghost {
                session,
                inputs,
                next: 0,
            });
        }
    }

    /// Call after each live step: the ghost plays its next old input, and ends after the last.
    pub fn after_step(&mut self) {
        let Some(ghost) = self.ghost.as_mut() else {
            return;
        };
        match ghost.inputs.get(ghost.next) {
            Some(input) => {
                ghost.session.step(input);
                ghost.next += 1;
            }
            None => self.ghost = None,
        }
    }

    /// Handles a key; `true` when it was rewind's (the runner keeps it from the game). F6 toggles the bar; while it
    /// is open the arrows move the cursor (Shift: a second), Enter resumes, and Shift is tracked.
    pub fn handle_key<S: ProfileStore, C: HostClock>(
        &mut self,
        live: &mut LiveSession<G, S, C>,
        key: KeyCode,
        down: bool,
    ) -> bool {
        match key {
            REWIND_KEY => {
                if down && !self.key_held {
                    match self.scrub {
                        Some(_) => self.resume(),
                        None => self.open(live),
                    }
                }
                self.key_held = down;
                return true;
            }
            KeyCode::ShiftLeft | KeyCode::ShiftRight => {
                self.shift[usize::from(key == KeyCode::ShiftRight)] = down;
                return self.is_scrubbing();
            }
            _ => {}
        }
        let Some(cursor) = self.scrub.as_ref().map(|s| s.cursor) else {
            return false;
        };
        let step = match self.shift.contains(&true) {
            true => G::TICK_RATE.max(1),
            false => 1,
        };
        let target = match key {
            KeyCode::ArrowLeft => cursor.saturating_sub(step),
            KeyCode::ArrowRight => cursor.saturating_add(step),
            KeyCode::Enter | KeyCode::NumpadEnter => {
                if down {
                    self.resume();
                }
                return true;
            }
            _ => return false,
        };
        if down {
            // The cursor stays inside the recorded window, which a seek can always reach.
            let _ = self.seek(live, target);
        }
        true
    }
}
