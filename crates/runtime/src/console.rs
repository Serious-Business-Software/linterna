//! In-game developer console: Backquote toggle, line editing with command history, and output
//! scrollback. Presentation only; never enters game state or replays.

use crate::input::KeyCode;
use crate::overlay::{self, DebugOverlay, LAYER, TEXT_PX};
use crate::profiler::Profiler;
use fixed::{Fx, Vec2Fx, WorldPos};
use game::session::Session;
use game::text::{Align, FontId, FontSize};
use game::{Color, DrawItem, DrawList, FillShape, Game, Rgba, Screen, Space};
use std::collections::VecDeque;
use std::path::Path;

/// First screen-space draw id of the developer console, clear of overlay and profiler ids.
pub const DRAW_ID: u32 = 0x7f20_0000;
/// Maximum output lines drawn above the input line at once.
pub const VISIBLE_OUTPUT_LINES: usize = 10;
const MARGIN: i32 = 8;
const PAD: i32 = 6;
const LINE_STEP: i32 = 20;
const BACKING: Rgba = Rgba::new(0, 0, 0, 210);

/// The key that opens and closes the developer console unless `Game::DEV_CONSOLE_KEY` is false.
pub const CONSOLE_KEY: KeyCode = KeyCode::Backquote;
/// Maximum submitted commands retained for Up/Down arrow history.
pub const MAX_HISTORY: usize = 32;
/// Maximum output lines retained in the scrollback buffer.
pub const MAX_OUTPUT_LINES: usize = 64;
/// Maximum characters stored in a single output line before truncating with `...`.
pub const MAX_OUTPUT_LINE_CHARS: usize = 512;
/// Maximum characters accepted in one input line.
pub const MAX_INPUT_CHARS: usize = 256;

const MOD_SHIFT_L: u8 = 1 << 0;
const MOD_SHIFT_R: u8 = 1 << 1;
const MOD_CTRL_L: u8 = 1 << 2;
const MOD_CTRL_R: u8 = 1 << 3;
const MOD_ALT_L: u8 = 1 << 4;
const MOD_ALT_R: u8 = 1 << 5;
const MOD_SUPER_L: u8 = 1 << 6;
const MOD_SUPER_R: u8 = 1 << 7;
const MOD_SHIFT_MASK: u8 = MOD_SHIFT_L | MOD_SHIFT_R;
const MOD_CTRL_MASK: u8 = MOD_CTRL_L | MOD_CTRL_R;
const MOD_ALT_MASK: u8 = MOD_ALT_L | MOD_ALT_R;
const MOD_SUPER_MASK: u8 = MOD_SUPER_L | MOD_SUPER_R;
const MOD_NON_SHIFT_MASK: u8 = MOD_CTRL_MASK | MOD_ALT_MASK | MOD_SUPER_MASK;

/// Outcome of passing a keyboard event to [`DevConsole::handle_key`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ConsoleAction {
    /// The console is closed and did not take this key; pass it to the game.
    Ignored,
    /// The console consumed this key; keep it from the game.
    Consumed,
    /// The user pressed Enter on a non-empty command line to execute.
    Submit(String),
}

/// Platform environment for file-writing commands (`trace`, `save-replay`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConsoleTarget {
    Desktop,
    Web,
}

/// One keyboard event routed through the developer console and debug overlay before UI or game
/// input sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DevKeyEvent<'a> {
    /// Mapped engine physical key, or `None` for unmapped/unidentified physical keys.
    pub key: Option<KeyCode>,
    pub down: bool,
    pub repeat: bool,
    pub text: Option<&'a str>,
    /// True while an in-game UI text field is actively editing.
    pub ui_editing: bool,
}

/// Shared keyboard router called by both the desktop runner and the web player.
///
/// Precedence:
/// 1. Open console consumes all keys (and executes submitted commands).
/// 2. Closed console toggles on plain `Backquote` only when `!event.ui_editing`; while editing UI
///    text, modifiers and deferred close-key repeats and releases stay synced passively.
/// 3. Debug overlay (`F3` / `F4`) consumes its keys when enabled.
/// 4. Everything else returns `false` and continues to UI and game input.
///
/// Whenever the console transitions from closed to open, `*console_opened` is set to `true` (so the
/// runner clears held game inputs) and `overlay.reset_held()` clears any held `F3`/`F4` state.
pub fn route_dev_key<G: Game>(
    console: &mut DevConsole,
    overlay: &mut DebugOverlay,
    profiler: &Profiler,
    console_opened: &mut bool,
    event: DevKeyEvent<'_>,
    target: ConsoleTarget,
    session: &Session<G>,
) -> bool {
    if console.is_open() || !event.ui_editing {
        let was_open = console.is_open();
        if let Some(code) = event.key {
            let action = console.handle_key(code, event.down, event.repeat, event.text);
            if !was_open && console.is_open() {
                *console_opened = true;
                overlay.reset_held();
            }
            match action {
                ConsoleAction::Ignored => {}
                ConsoleAction::Consumed => return true,
                ConsoleAction::Submit(line) => {
                    console.execute(&line, session, overlay, profiler, target);
                    return true;
                }
            }
        } else if console.is_open() {
            if event.down
                && let Some(text) = event.text
            {
                console.handle_text(text);
            }
            return true;
        }
    } else if let Some(code) = event.key
        && console.sync_passive_key(code, event.down)
    {
        return true;
    }
    if let Some(code) = event.key
        && overlay.takes(&crate::input::DeviceEvent::Key(code, event.down))
    {
        return true;
    }
    false
}

/// Returns `true` when the runner should clear held game inputs for the current frame (while the
/// console is open, or after it opened and closed since the previous frame). Always clears
/// `*console_opened` when checked so an earlier open cannot wipe keys pressed after closing.
pub fn take_clear_held(console: &DevConsole, console_opened: &mut bool) -> bool {
    let opened = std::mem::take(console_opened);
    console.is_open() || opened
}

/// Runner-side developer console state: open/closed, input line, scrollback output, and history.
pub struct DevConsole {
    open: bool,
    key_enabled: bool,
    toggle_held: bool,
    escape_held: bool,
    mods: u8,
    input: String,
    output: VecDeque<String>,
    history: VecDeque<String>,
    history_cursor: Option<usize>,
    draft: String,
}

impl DevConsole {
    pub fn new(key_enabled: bool) -> DevConsole {
        DevConsole {
            open: false,
            key_enabled,
            toggle_held: false,
            escape_held: false,
            mods: 0,
            input: String::new(),
            output: VecDeque::new(),
            history: VecDeque::new(),
            history_cursor: None,
            draft: String::new(),
        }
    }

    pub fn for_game<G: Game>() -> DevConsole {
        DevConsole::new(G::DEV_CONSOLE_KEY)
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn key_enabled(&self) -> bool {
        self.key_enabled
    }

    pub fn open(&mut self) {
        self.open = true;
    }

    pub fn close(&mut self) {
        self.open = false;
    }

    pub fn toggle(&mut self) {
        self.open = !self.open;
    }

    pub fn input(&self) -> &str {
        &self.input
    }

    pub fn output(&self) -> &VecDeque<String> {
        &self.output
    }

    pub fn history(&self) -> &VecDeque<String> {
        &self.history
    }

    /// Appends `line` to scrollback, splitting multi-line strings, stripping control characters,
    /// and capping each stored line to [`MAX_OUTPUT_LINE_CHARS`].
    pub fn push_output(&mut self, line: impl Into<String>) {
        let raw = line.into();
        for segment in raw.split('\n') {
            let clean: String = segment.chars().filter(|c| !c.is_control()).collect();
            let capped = cap_line(&clean, MAX_OUTPUT_LINE_CHARS);
            if self.output.len() == MAX_OUTPUT_LINES {
                self.output.pop_front();
            }
            self.output.push_back(capped);
        }
    }

    /// Updates the platform Super/Cmd/Win modifier bits (not part of `runtime::input::KeyCode`).
    pub fn set_super_held(&mut self, down: bool) {
        if down {
            self.mods |= MOD_SUPER_MASK;
        } else {
            self.mods &= !MOD_SUPER_MASK;
        }
    }

    /// Updates the left (`left = true`) or right (`left = false`) Super/Cmd/Win modifier bit
    /// independently so releasing one keeps the other active.
    pub fn set_super_key(&mut self, left: bool, down: bool) {
        let bit = if left { MOD_SUPER_L } else { MOD_SUPER_R };
        if down {
            self.mods |= bit;
        } else {
            self.mods &= !bit;
        }
    }

    /// Reconciles all four modifier groups from a host `ModifiersChanged` report without clobbering
    /// left/right side tracking when a group is already active.
    pub fn sync_modifiers(&mut self, shift: bool, ctrl: bool, alt: bool, super_key: bool) {
        for (active, mask, primary) in [
            (shift, MOD_SHIFT_MASK, MOD_SHIFT_L),
            (ctrl, MOD_CTRL_MASK, MOD_CTRL_L),
            (alt, MOD_ALT_MASK, MOD_ALT_L),
            (super_key, MOD_SUPER_MASK, MOD_SUPER_L),
        ] {
            if !active {
                self.mods &= !mask;
            } else if self.mods & mask == 0 {
                self.mods |= primary;
            }
        }
    }

    /// Appends printable text from an unmapped or unidentified physical key while the console is
    /// open (such as numpad `/`, `-`, `.` or ISO `IntlBackslash`). Returns `true` when open.
    pub fn handle_text(&mut self, text: &str) -> bool {
        if !self.open {
            return false;
        }
        if !self.shortcut_mod_held() {
            self.append_printable(text);
        }
        true
    }

    /// Clears tracked modifier and toggle/escape hold state (for example on window focus loss).
    pub fn reset_modifiers(&mut self) {
        self.toggle_held = false;
        self.escape_held = false;
        self.mods = 0;
    }

    /// Updates held modifier and close-key state while the console is closed and bypassed (such as
    /// during UI text editing). Returns `true` when consuming a deferred close-key repeat or release.
    pub fn sync_passive_key(&mut self, key: KeyCode, down: bool) -> bool {
        self.update_modifier(key, down);
        if key == CONSOLE_KEY && self.toggle_held {
            if !down {
                self.toggle_held = false;
            }
            return true;
        }
        if key == KeyCode::Escape && self.escape_held {
            if !down {
                self.escape_held = false;
            }
            return true;
        }
        false
    }

    fn update_modifier(&mut self, key: KeyCode, down: bool) {
        let bit = match key {
            KeyCode::ShiftLeft => MOD_SHIFT_L,
            KeyCode::ShiftRight => MOD_SHIFT_R,
            KeyCode::ControlLeft => MOD_CTRL_L,
            KeyCode::ControlRight => MOD_CTRL_R,
            KeyCode::AltLeft => MOD_ALT_L,
            KeyCode::AltRight => MOD_ALT_R,
            _ => return,
        };
        if down {
            self.mods |= bit;
        } else {
            self.mods &= !bit;
        }
    }

    fn shift_held(&self) -> bool {
        self.mods & MOD_SHIFT_MASK != 0
    }

    fn non_shift_mod_held(&self) -> bool {
        self.mods & MOD_NON_SHIFT_MASK != 0
    }

    /// True when a plain Ctrl (without Alt/AltGr) or Super/Cmd shortcut modifier is held.
    fn shortcut_mod_held(&self) -> bool {
        let ctrl = self.mods & MOD_CTRL_MASK != 0;
        let alt = self.mods & MOD_ALT_MASK != 0;
        let super_key = self.mods & MOD_SUPER_MASK != 0;
        super_key || (ctrl && !alt)
    }

    /// Appends the open console panel to `out` on the default landscape screen.
    pub fn draw(&self, out: &mut DrawList) {
        self.draw_on(out, Screen::LANDSCAPE.size);
    }

    /// Appends the open console panel to `out` at the bottom of a screen of `size` virtual pixels.
    /// Does nothing while closed; never modifies items already in `out`.
    pub fn draw_on(&self, out: &mut DrawList, size: [u16; 2]) {
        if !self.open {
            return;
        }
        let [screen_w, screen_h] = size.map(i32::from);
        let width = (screen_w - 2 * MARGIN).max(PAD * 2);
        let max_text = (width - 2 * PAD).max(0);
        let font = FontId::DEFAULT.font().size(TEXT_PX);

        let skip = self.output.len().saturating_sub(VISIBLE_OUTPUT_LINES);
        let mut lines: Vec<String> = self
            .output
            .iter()
            .skip(skip)
            .map(|line| match font {
                Some(f) => fit_end(f, line, max_text),
                None => line.clone(),
            })
            .collect();
        lines.push(match font {
            Some(f) => fit_input(f, &self.input, max_text),
            None => format!("> {}_", self.input),
        });

        let height = overlay::panel_height(lines.len());
        let top = (screen_h - MARGIN - height).max(MARGIN);
        let half = Vec2Fx::new(Fx::ratio(width, 2), Fx::ratio(height, 2));
        let backing = DrawItem::Fill {
            center: WorldPos::from_units(Fx::from_int(MARGIN), Fx::from_int(top)).offset(half),
            half,
            shape: FillShape::Rect,
            color: BACKING,
            layer: LAYER - 1,
        };
        out.push_in(Space::Screen, DRAW_ID, true, backing);
        for (n, line) in (0u32..).zip(lines) {
            let text = DrawItem::Text {
                pos: WorldPos::from_units(
                    Fx::from_int(MARGIN + PAD),
                    Fx::from_int(top + PAD + LINE_STEP * n as i32),
                ),
                text: line,
                font: FontId::DEFAULT,
                px: TEXT_PX,
                color: Color::White,
                align: Align::Left,
                max_width: None,
                layer: LAYER,
            };
            out.push_in(Space::Screen, DRAW_ID + 1 + n, true, text);
        }
    }

    /// Feeds one key event to the console. While open, all keys are consumed so none reach the game.
    pub fn handle_key(
        &mut self,
        key: KeyCode,
        down: bool,
        repeat: bool,
        text: Option<&str>,
    ) -> ConsoleAction {
        self.update_modifier(key, down);
        if key == KeyCode::Escape && self.escape_held {
            if !down {
                self.escape_held = false;
            }
            return ConsoleAction::Consumed;
        }
        if key == CONSOLE_KEY && self.key_enabled {
            let plain_toggle = !self.shift_held() && !self.non_shift_mod_held();
            if down && (plain_toggle || self.toggle_held) {
                if !repeat && !self.toggle_held {
                    self.toggle();
                    self.toggle_held = true;
                }
                return ConsoleAction::Consumed;
            }
            if !down && self.toggle_held {
                self.toggle_held = false;
                return ConsoleAction::Consumed;
            }
        }
        if !self.open {
            return ConsoleAction::Ignored;
        }
        if !down {
            return ConsoleAction::Consumed;
        }
        match key {
            KeyCode::Escape if !repeat => {
                self.close();
                self.escape_held = true;
            }
            KeyCode::Enter | KeyCode::NumpadEnter if !repeat => {
                let raw = std::mem::take(&mut self.input);
                self.history_cursor = None;
                self.draft.clear();
                let trimmed = raw.trim().to_string();
                if !trimmed.is_empty() {
                    if self.history.back() != Some(&trimmed) {
                        if self.history.len() == MAX_HISTORY {
                            self.history.pop_front();
                        }
                        self.history.push_back(trimmed.clone());
                    }
                    return ConsoleAction::Submit(trimmed);
                }
            }
            KeyCode::Backspace => {
                self.input.pop();
                self.history_cursor = None;
            }
            KeyCode::ArrowUp => self.history_prev(),
            KeyCode::ArrowDown => self.history_next(),
            _ => self.insert_text(key, text),
        }
        ConsoleAction::Consumed
    }

    fn history_prev(&mut self) {
        if self.history.is_empty() {
            return;
        }
        let next = match self.history_cursor {
            None => {
                self.draft = self.input.clone();
                self.history.len() - 1
            }
            Some(0) => 0,
            Some(i) => i - 1,
        };
        self.history_cursor = Some(next);
        self.input = self.history[next].clone();
    }

    fn history_next(&mut self) {
        let Some(curr) = self.history_cursor else {
            return;
        };
        if curr + 1 < self.history.len() {
            let next = curr + 1;
            self.history_cursor = Some(next);
            self.input = self.history[next].clone();
        } else {
            self.history_cursor = None;
            self.input = std::mem::take(&mut self.draft);
        }
    }

    fn append_printable(&mut self, text: &str) {
        let remaining = MAX_INPUT_CHARS.saturating_sub(self.input.chars().count());
        for ch in text.chars().filter(|c| !c.is_control()).take(remaining) {
            self.input.push(ch);
            self.history_cursor = None;
        }
    }

    fn insert_text(&mut self, key: KeyCode, text: Option<&str>) {
        if self.shortcut_mod_held() {
            return;
        }
        if let Some(s) = text {
            self.append_printable(s);
        } else if !self.non_shift_mod_held()
            && self.input.chars().count() < MAX_INPUT_CHARS
            && let Some(ch) = key_to_ascii(key, self.shift_held())
        {
            self.input.push(ch);
            self.history_cursor = None;
        }
    }

    /// Runs a runner-side command against immutable `session` state plus overlay and profiler.
    /// No command mutates game state (`pause`, `resume`, `step`, and `speed` are omitted because
    /// the windowed and web runners do not have a paused-stepping or runner time-scaling path).
    pub fn execute<G: Game>(
        &mut self,
        line: &str,
        session: &Session<G>,
        overlay: &mut DebugOverlay,
        profiler: &Profiler,
        target: ConsoleTarget,
    ) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            return;
        }
        self.push_output(format!("> {trimmed}"));
        let parts = match split_args(trimmed) {
            Ok(parts) if !parts.is_empty() => parts,
            Ok(_) => return,
            Err(err) => return self.push_output(err),
        };
        let args: Vec<&str> = parts[1..].iter().map(String::as_str).collect();
        match parts[0].as_str() {
            "help" => {
                if !args.is_empty() {
                    return self.push_output("usage: help");
                }
                self.push_output(
                    "commands: help, overlay [on|off], profile [on|off], hash, state <ptr>, trace <ticks> <path>, save-replay <path>",
                );
            }
            "overlay" => match args.as_slice() {
                [] => {
                    overlay.toggle();
                    self.push_output(if overlay.is_shown() {
                        "overlay shown"
                    } else {
                        "overlay hidden"
                    });
                }
                ["on"] => {
                    overlay.set_shown(true);
                    self.push_output("overlay shown");
                }
                ["off"] => {
                    overlay.set_shown(false);
                    self.push_output("overlay hidden");
                }
                _ => self.push_output("usage: overlay [on|off]"),
            },
            "profile" => match args.as_slice() {
                [] => {
                    if !overlay.is_shown() {
                        overlay.set_shown(true);
                        overlay.set_profiler(true);
                    } else {
                        overlay.toggle_profiler();
                    }
                    self.push_output(if overlay.is_profiler() {
                        "profiler view on"
                    } else {
                        "profiler view off (stats)"
                    });
                }
                ["on"] => {
                    overlay.set_shown(true);
                    overlay.set_profiler(true);
                    self.push_output("profiler view on");
                }
                ["off"] => {
                    overlay.set_profiler(false);
                    self.push_output("profiler view off (stats)");
                }
                _ => self.push_output("usage: profile [on|off]"),
            },
            "hash" => {
                if !args.is_empty() {
                    return self.push_output("usage: hash");
                }
                self.push_output(format!(
                    "tick {}, hash {}",
                    session.tick_index(),
                    session.hash().to_hex(),
                ));
            }
            "state" => self.cmd_state(&args, session),
            "trace" => self.cmd_trace(&args, profiler, target),
            "save-replay" => self.cmd_save_replay(&args, session, target),
            other => self.push_output(format!("unknown command {other:?}; type 'help'")),
        }
    }

    fn cmd_state<G: Game>(&mut self, args: &[&str], session: &Session<G>) {
        if args.len() != 1 {
            self.push_output("usage: state <json-pointer>");
            return;
        }
        let ptr = args[0];
        if let Err(err) = validate_pointer(ptr) {
            self.push_output(err);
            return;
        }
        let summary = || crate::state_summary::summarize(session.state(), MAX_OUTPUT_LINE_CHARS);
        if let Some(line) = ptr.is_empty().then(summary).flatten() {
            return self.push_output(line);
        }
        match session.state_json() {
            Ok(root) => match root.pointer(ptr) {
                Some(val) if ptr.is_empty() => self.push_output(format_state_root(val)),
                Some(val) => self.push_output(val.to_string()),
                None => self.push_output(format!("no value at {ptr:?}")),
            },
            Err(e) => self.push_output(format!("state error: {e}")),
        }
    }

    fn cmd_trace(&mut self, args: &[&str], profiler: &Profiler, target: ConsoleTarget) {
        if target == ConsoleTarget::Web {
            self.push_output("trace export is not available on the web");
            return;
        }
        if args.len() != 2 {
            self.push_output("usage: trace <ticks> <path>");
            return;
        }
        let Ok(ticks) = args[0].parse::<usize>() else {
            self.push_output(format!("invalid tick count {:?}", args[0]));
            return;
        };
        if ticks == 0 {
            self.push_output("tick count must be at least 1");
            return;
        }
        match crate::trace::write_chrome_trace(profiler, ticks, Path::new(args[1])) {
            Ok(m) => self.push_output(format!(
                "wrote {} ticks ({} events) to {}",
                m.ticks, m.events, args[1]
            )),
            Err(e) => self.push_output(format!("trace failed: {e}")),
        }
    }

    fn cmd_save_replay<G: Game>(
        &mut self,
        args: &[&str],
        session: &Session<G>,
        target: ConsoleTarget,
    ) {
        if target == ConsoleTarget::Web {
            self.push_output("save-replay is not available on the web");
            return;
        }
        if args.len() != 1 {
            self.push_output("usage: save-replay <path>");
            return;
        }
        let replay = match session.try_record() {
            Ok(r) => r,
            Err(e) => return self.push_output(format!("save-replay failed: {e}")),
        };
        let path = Path::new(args[0]);
        let write = serde_json::to_string(&replay)
            .map_err(|e| std::io::Error::other(e.to_string()))
            .and_then(|json| {
                if let Some(p) = path.parent()
                    && !p.as_os_str().is_empty()
                {
                    std::fs::create_dir_all(p)?;
                }
                std::fs::write(path, json)
            });
        match write {
            Ok(()) => self.push_output(format!(
                "saved replay ({} ticks) to {}",
                replay.inputs.len(),
                args[0]
            )),
            Err(e) => self.push_output(format!("save-replay failed: {e}")),
        }
    }
}

fn format_state_root(val: &serde_json::Value) -> String {
    match val {
        serde_json::Value::Object(map) => {
            let n = map.len();
            let noun = if n == 1 { "key" } else { "keys" };
            if n == 0 {
                return "object (0 keys)".to_string();
            }
            let mut out = format!("object ({n} {noun}): ");
            let mut chars = out.chars().count();
            for (i, key) in map.keys().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                    chars += 2;
                }
                let quoted = serde_json::to_string(key).unwrap_or_else(|_| format!("{key:?}"));
                chars += quoted.chars().count();
                out.push_str(&quoted);
                if chars > MAX_OUTPUT_LINE_CHARS {
                    break;
                }
            }
            out
        }
        serde_json::Value::Array(items) => {
            let n = items.len();
            let noun = if n == 1 { "item" } else { "items" };
            format!("array ({n} {noun})")
        }
        other => other.to_string(),
    }
}

fn split_args(line: &str) -> Result<Vec<String>, String> {
    let mut args = Vec::new();
    let mut cur = String::new();
    let mut in_token = false;
    let mut in_quotes = false;
    let mut chars = line.chars();
    while let Some(ch) = chars.next() {
        if in_quotes {
            match ch {
                '"' => in_quotes = false,
                '\\' => match chars.next() {
                    Some(esc) => cur.push(esc),
                    None => return Err("unterminated escape in quoted argument".into()),
                },
                other => cur.push(other),
            }
        } else {
            match ch {
                '"' => {
                    in_quotes = true;
                    in_token = true;
                }
                c if c.is_whitespace() => {
                    if in_token {
                        args.push(std::mem::take(&mut cur));
                        in_token = false;
                    }
                }
                other => {
                    cur.push(other);
                    in_token = true;
                }
            }
        }
    }
    if in_quotes {
        return Err("unterminated quoted argument".into());
    }
    if in_token {
        args.push(cur);
    }
    Ok(args)
}

fn cap_line(line: &str, max_chars: usize) -> String {
    if line.chars().count() <= max_chars {
        return line.to_string();
    }
    let keep = max_chars.saturating_sub(3);
    let end = line
        .char_indices()
        .nth(keep)
        .map_or(line.len(), |(idx, _)| idx);
    format!("{}...", &line[..end])
}

fn fit_end(font: &FontSize, line: &str, max: i32) -> String {
    if ceil_px(game::text::measure(font, line)) <= max {
        return line.to_string();
    }
    let ellipsis = game::text::measure(font, "...");
    let mut width = Fx::ZERO;
    let mut end = 0;
    for (idx, ch) in line.char_indices() {
        let next = width.add(font.glyph(ch).advance);
        if ceil_px(next.add(ellipsis)) > max {
            break;
        }
        width = next;
        end = idx + ch.len_utf8();
    }
    format!("{}...", &line[..end])
}

fn fit_input(font: &FontSize, input: &str, max: i32) -> String {
    let cursor = game::text::measure(font, "_");
    let total = game::text::measure(font, "> ")
        .add(game::text::measure(font, input))
        .add(cursor);
    if ceil_px(total) <= max {
        return format!("> {input}_");
    }
    let chrome = game::text::measure(font, "> ...").add(cursor);
    let mut width = Fx::ZERO;
    let mut start = input.len();
    for (idx, ch) in input.char_indices().rev() {
        let next = width.add(font.glyph(ch).advance);
        if ceil_px(next.add(chrome)) > max {
            break;
        }
        width = next;
        start = idx;
    }
    format!("> ...{}_", &input[start..])
}

fn ceil_px(v: Fx) -> i32 {
    (v.raw() + 0xffff) >> 16
}

fn validate_pointer(ptr: &str) -> Result<(), String> {
    if ptr.is_empty() {
        return Ok(());
    }
    if !ptr.starts_with('/') {
        return Err(format!("JSON pointer {ptr:?} must start with '/'"));
    }
    let mut chars = ptr.chars();
    while let Some(c) = chars.next() {
        if c == '~' && !matches!(chars.next(), Some('0' | '1')) {
            return Err(format!(
                "invalid escape in JSON pointer {ptr:?}: '~' must be followed by '0' or '1'"
            ));
        }
    }
    Ok(())
}

const ASCII_KEYS: &[(KeyCode, char, char)] = &[
    (KeyCode::KeyA, 'a', 'A'),
    (KeyCode::KeyB, 'b', 'B'),
    (KeyCode::KeyC, 'c', 'C'),
    (KeyCode::KeyD, 'd', 'D'),
    (KeyCode::KeyE, 'e', 'E'),
    (KeyCode::KeyF, 'f', 'F'),
    (KeyCode::KeyG, 'g', 'G'),
    (KeyCode::KeyH, 'h', 'H'),
    (KeyCode::KeyI, 'i', 'I'),
    (KeyCode::KeyJ, 'j', 'J'),
    (KeyCode::KeyK, 'k', 'K'),
    (KeyCode::KeyL, 'l', 'L'),
    (KeyCode::KeyM, 'm', 'M'),
    (KeyCode::KeyN, 'n', 'N'),
    (KeyCode::KeyO, 'o', 'O'),
    (KeyCode::KeyP, 'p', 'P'),
    (KeyCode::KeyQ, 'q', 'Q'),
    (KeyCode::KeyR, 'r', 'R'),
    (KeyCode::KeyS, 's', 'S'),
    (KeyCode::KeyT, 't', 'T'),
    (KeyCode::KeyU, 'u', 'U'),
    (KeyCode::KeyV, 'v', 'V'),
    (KeyCode::KeyW, 'w', 'W'),
    (KeyCode::KeyX, 'x', 'X'),
    (KeyCode::KeyY, 'y', 'Y'),
    (KeyCode::KeyZ, 'z', 'Z'),
    (KeyCode::Digit0, '0', ')'),
    (KeyCode::Digit1, '1', '!'),
    (KeyCode::Digit2, '2', '@'),
    (KeyCode::Digit3, '3', '#'),
    (KeyCode::Digit4, '4', '$'),
    (KeyCode::Digit5, '5', '%'),
    (KeyCode::Digit6, '6', '^'),
    (KeyCode::Digit7, '7', '&'),
    (KeyCode::Digit8, '8', '*'),
    (KeyCode::Digit9, '9', '('),
    (KeyCode::Space, ' ', ' '),
    (KeyCode::Minus, '-', '_'),
    (KeyCode::Equal, '=', '+'),
    (KeyCode::Period, '.', '>'),
    (KeyCode::Comma, ',', '<'),
    (KeyCode::Slash, '/', '?'),
    (KeyCode::Backslash, '\\', '|'),
    (KeyCode::Semicolon, ';', ':'),
    (KeyCode::Quote, '\'', '"'),
    (KeyCode::BracketLeft, '[', '{'),
    (KeyCode::BracketRight, ']', '}'),
    (KeyCode::Backquote, '`', '~'),
];

fn key_to_ascii(key: KeyCode, shift: bool) -> Option<char> {
    ASCII_KEYS
        .iter()
        .find(|&&(k, _, _)| k == key)
        .map(|&(_, plain, shifted)| if shift { shifted } else { plain })
}
