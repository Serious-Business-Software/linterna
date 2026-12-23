//! Development rewind and branch (`docs/superpowers/specs/2026-12-17-moment-links-and-rewind-design.md`, part 2):
//! F6 pauses and opens a scrub bar over the last [`WINDOW_SECONDS`] of play, the arrows move through it (a second
//! at a time with Shift), and F6 or Enter resumes from the cursor, so live input replaces the old future: a branch.
//! The old future plays on beside it as a ghost session. Everything goes through `Session::seek`, so a branch is
//! exactly a fresh run with the same inputs. Runners create a controller only when [`AVAILABLE`]. Each move
//! re-runs the ticks from the session's latest snapshot before the cursor: at most a second early on, more in a long
//! session, whose 64 snapshots spread further apart.

use crate::input::KeyCode;
use crate::launch::{HostClock, LiveSession, ProfileStore};
use crate::overlay::{LAYER, TEXT_PX};
use fixed::{Fx, StateHash, Vec2Fx, WorldPos};
use game::session::{Session, SessionError};
use game::text::{Align, FontId};
use game::{Color, DrawItem, DrawList, FillShape, Game, Inputs, Rgba, Space};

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

    /// Closes the bar and drops the ghost, for when the live session is replaced or stepped outside the bar (a new
    /// session, a loaded save, a config reload, a background tick): neither belongs to what runs next.
    pub fn close(&mut self) {
        self.scrub = None;
        self.ghost = None;
    }

    /// Whether Shift is held, from the window's modifier state, which stays right when a key release goes elsewhere
    /// (to the console, or another window).
    pub fn set_shift(&mut self, held: bool) {
        self.shift = [held, false];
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

/// The first draw id of the bar and the ghost.
pub const DRAW_ID: u32 = 0x7f40_0000;
const MARGIN: i32 = 24;
const BAR_HEIGHT: i32 = 10;
const BACKING: Rgba = Rgba::new(0, 0, 0, 190);
const PAST: Rgba = Rgba::new(120, 170, 255, 230);
const OLD_FUTURE: Rgba = Rgba::new(255, 255, 255, 70);
const GHOST: Rgba = Rgba::new(255, 255, 255, 110);

fn screen_rect(out: &mut DrawList, id: u32, x: [i32; 2], y: [i32; 2], color: Rgba, layer: i8) {
    let half = Vec2Fx::new(Fx::ratio(x[1] - x[0], 2), Fx::ratio(y[1] - y[0], 2));
    let corner = WorldPos::from_units(Fx::from_int(x[0]), Fx::from_int(y[0]));
    let item = DrawItem::Fill {
        center: corner.offset(half),
        half,
        shape: FillShape::Rect,
        color,
        layer,
    };
    out.push_in(Space::Screen, id, true, item);
}

impl<G: Game> Rewind<G> {
    /// Whether [`Rewind::draw_on`] or [`Rewind::draw_3d_on`] draws anything: the bar is open, or a ghost has a position.
    pub fn shows(&self) -> bool {
        self.is_scrubbing()
            || self
                .ghost()
                .is_some_and(|g| G::ghost(g.state()).is_some() || G::ghost_3d(g.state()).is_some())
    }

    /// Appends a translucent 3D ghost sphere marker when `G::ghost_3d` returns `Some`.
    pub fn draw_3d_on(&self, out: &mut game::d3::DrawList3d) {
        if let Some(ghost) = self.ghost()
            && let Some(pos) = G::ghost_3d(ghost.state())
        {
            use game::d3::*;
            let mat = Material3d {
                alpha_mode: AlphaMode3d::Blend,
                ..Material3d::pbr(Color::Rgba(GHOST))
            };
            out.push(
                DRAW_ID,
                DrawItem3d::Primitive {
                    pose: Pose3d {
                        pos,
                        rot: fixed::QuatFx::IDENTITY,
                    },
                    scale: fixed::Vec3Fx::splat(Fx::ratio(1, 2)),
                    shape: Primitive3d::Sphere,
                    material: mat,
                    cast_shadows: false,
                },
            );
        }
    }

    /// The ticks a frame runs: none while the bar is open, else `due`.
    pub fn frame_ticks(&self, due: u32) -> u32 {
        if self.is_scrubbing() { 0 } else { due }
    }

    /// The x of `tick` on a bar from `left` to `right` over the ticks `first..=end`.
    pub fn bar_x(first: u32, end: u32, tick: u32, [left, right]: [i32; 2]) -> i32 {
        let span = i64::from(end.saturating_sub(first).max(1));
        let along = i64::from(tick.clamp(first, end) - first);
        left + (i64::from(right - left) * along / span) as i32
    }

    /// Appends the open bar along the bottom of a screen of `size` virtual pixels (the window, a dim old future
    /// past the cursor, the cursor and a line of help), and the ghost's marker in the world.
    pub fn draw_on(&self, out: &mut DrawList, size: [u16; 2]) {
        if let Some(ghost) = self.ghost()
            && let Some(center) = G::ghost(ghost.state())
        {
            let r = G::view(ghost.state()).half_height / Fx::from_int(24);
            let (half, shape) = (Vec2Fx::new(r, r), FillShape::Ellipse);
            let item = DrawItem::Fill {
                center,
                half,
                shape,
                color: GHOST,
                layer: LAYER - 2,
            };
            out.push_in(Space::World, DRAW_ID, false, item);
        }
        let Some([first, cursor, end]) = self.bar() else {
            return;
        };
        let [w, h] = size.map(i32::from);
        let (x, y) = (
            [MARGIN, (w - MARGIN).max(MARGIN + 1)],
            [h - MARGIN - BAR_HEIGHT, h - MARGIN],
        );
        let at = |tick| Rewind::<G>::bar_x(first, end, tick, x);
        screen_rect(out, DRAW_ID + 1, x, y, BACKING, LAYER - 1);
        screen_rect(out, DRAW_ID + 2, [x[0], at(cursor)], y, PAST, LAYER);
        screen_rect(out, DRAW_ID + 3, [at(cursor), x[1]], y, OLD_FUTURE, LAYER);
        let c = at(cursor);
        screen_rect(
            out,
            DRAW_ID + 4,
            [c - 2, c + 2],
            [y[0] - 6, y[1] + 6],
            Rgba::new(255, 255, 255, 255),
            LAYER,
        );
        let text = DrawItem::Text {
            pos: WorldPos::from_units(
                Fx::from_int(x[0]),
                Fx::from_int(y[0] - 12 - i32::from(TEXT_PX)),
            ),
            text: format!(
                "Rewind: tick {cursor} of {end}. Left and Right move (Shift: a second); F6 plays on."
            ),
            font: FontId::DEFAULT,
            px: TEXT_PX,
            color: Color::White,
            align: Align::Left,
            max_width: None,
            layer: LAYER,
        };
        out.push_in(Space::Screen, DRAW_ID + 5, true, text);
    }
}
