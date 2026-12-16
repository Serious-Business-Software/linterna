//! Browser-side developer tools: debug overlay (F3), profiler view (F4), and developer console
//! (Backquote), shared between the wasm32 player loop and native tests.

use game::profile::{ProfileClock, ScopeRecorder};
use game::session::Session;
use game::{DrawList, Game};
use runtime::console::{ConsoleAction, ConsoleTarget, DevConsole};
use runtime::input::{DeviceEvent, KeyCode};
use runtime::overlay::{DebugOverlay, FrameTimes, OverlayStats};
use runtime::profiler::{MonotonicClock, Profiler};
use std::sync::Arc;

/// Overlay, profiler, scope recorder, and developer console state owned by the browser player.
pub struct WebDevTools {
    pub overlay: DebugOverlay,
    pub profiler: Profiler,
    pub recorder: ScopeRecorder,
    pub console: DevConsole,
    opened_since_frame: bool,
}

impl WebDevTools {
    /// Creates web dev tools for `G` using `MonotonicClock` and the game's key opt-outs.
    pub fn for_game<G: Game>() -> WebDevTools {
        WebDevTools::with_clock::<G>(Arc::new(MonotonicClock::new()))
    }

    /// Creates web dev tools for `G` backed by a caller-supplied `clock` (for deterministic tests).
    pub fn with_clock<G: Game>(clock: Arc<dyn ProfileClock>) -> WebDevTools {
        WebDevTools {
            overlay: DebugOverlay::for_game::<G>(false),
            profiler: Profiler::new(),
            recorder: ScopeRecorder::new(clock),
            console: DevConsole::for_game::<G>(),
            opened_since_frame: false,
        }
    }

    /// True when either the overlay or the developer console will draw into the overlay list.
    pub fn is_drawn(&self) -> bool {
        self.overlay.is_shown() || self.console.is_open()
    }

    /// Clears recorded profiler ticks (called when a new session starts).
    pub fn clear_profiler(&mut self) {
        self.profiler.clear();
    }

    /// Clears tracked modifier and overlay key-hold state on focus loss.
    pub fn reset_modifiers(&mut self) {
        self.console.reset_modifiers();
        self.overlay.reset_held();
    }

    /// Updates the browser Super/Cmd/Meta modifier bits.
    pub fn set_super_held(&mut self, down: bool) {
        self.console.set_super_held(down);
    }

    /// Updates left (`left = true`) or right (`left = false`) Super/Cmd/Meta independently.
    pub fn set_super_key(&mut self, left: bool, down: bool) {
        self.console.set_super_key(left, down);
    }

    /// Reconciles Shift, Control, Alt, and Super modifier state from `ModifiersChanged`.
    pub fn sync_modifiers(&mut self, shift: bool, ctrl: bool, alt: bool, super_key: bool) {
        self.console.sync_modifiers(shift, ctrl, alt, super_key);
    }

    /// Returns `true` if held game keys should be cleared this frame (while the console is open,
    /// or after it opened and closed since the previous frame).
    pub fn take_clear_keys(&mut self) -> bool {
        self.console.is_open() || std::mem::take(&mut self.opened_since_frame)
    }

    /// Routes one browser keyboard event through the console and overlay before game input sees it.
    /// Returns `true` when the event was consumed and must not be forwarded to the game.
    pub fn handle_key<G: Game>(
        &mut self,
        key: Option<KeyCode>,
        down: bool,
        repeat: bool,
        text: Option<&str>,
        ui_editing: bool,
        session: &Session<G>,
    ) -> bool {
        if self.console.is_open() || !ui_editing {
            let was_open = self.console.is_open();
            if let Some(code) = key {
                let action = self.console.handle_key(code, down, repeat, text);
                if !was_open && self.console.is_open() {
                    self.opened_since_frame = true;
                    self.overlay.reset_held();
                }
                match action {
                    ConsoleAction::Ignored => {}
                    ConsoleAction::Consumed => return true,
                    ConsoleAction::Submit(line) => {
                        self.console.execute(
                            &line,
                            session,
                            &mut self.overlay,
                            &self.profiler,
                            ConsoleTarget::Web,
                        );
                        return true;
                    }
                }
            } else if self.console.is_open() {
                if down && let Some(text) = text {
                    self.console.handle_text(text);
                }
                return true;
            }
        } else if let Some(code) = key
            && self.console.sync_passive_key(code, down)
        {
            return true;
        }
        if let Some(code) = key
            && self.overlay.takes(&DeviceEvent::Key(code, down))
        {
            return true;
        }
        false
    }

    /// Draws the active overlay view (stats or profiler) and open console into `out`.
    pub fn draw_into(
        &self,
        out: &mut DrawList,
        stats: OverlayStats,
        times: FrameTimes,
        screen_size: [u16; 2],
    ) {
        if self.overlay.is_shown() {
            if self.overlay.is_profiler() {
                self.profiler.summary().draw(out);
            } else {
                stats.draw(out);
                times.draw(out);
            }
        }
        if self.console.is_open() {
            self.console.draw_on(out, screen_size);
        }
    }
}
