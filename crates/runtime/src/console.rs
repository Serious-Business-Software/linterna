//! In-game developer console: Backquote toggle, line editing with command history, and output
//! scrollback. Presentation only; never enters game state or replays.

use crate::input::KeyCode;
use game::Game;
use std::collections::VecDeque;

/// The key that opens and closes the developer console unless `Game::DEV_CONSOLE_KEY` is false.
pub const CONSOLE_KEY: KeyCode = KeyCode::Backquote;
/// Maximum submitted commands retained for Up/Down arrow history.
pub const MAX_HISTORY: usize = 32;
/// Maximum output lines retained in the scrollback buffer.
pub const MAX_OUTPUT_LINES: usize = 64;
/// Maximum characters accepted in one input line.
pub const MAX_INPUT_CHARS: usize = 256;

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

/// Runner-side developer console state: open/closed, input line, scrollback output, and history.
pub struct DevConsole {
    open: bool,
    key_enabled: bool,
    toggle_held: bool,
    shift_held: bool,
    mod_held: bool,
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
            shift_held: false,
            mod_held: false,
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

    pub fn push_output(&mut self, line: impl Into<String>) {
        if self.output.len() == MAX_OUTPUT_LINES {
            self.output.pop_front();
        }
        self.output.push_back(line.into());
    }

    /// Feeds one key event to the console. While open, all keys are consumed so none reach the game.
    pub fn handle_key(
        &mut self,
        key: KeyCode,
        down: bool,
        repeat: bool,
        text: Option<&str>,
    ) -> ConsoleAction {
        match key {
            KeyCode::ShiftLeft | KeyCode::ShiftRight => self.shift_held = down,
            KeyCode::ControlLeft | KeyCode::ControlRight | KeyCode::AltLeft | KeyCode::AltRight => {
                self.mod_held = down;
            }
            _ => {}
        }
        if key == CONSOLE_KEY && self.key_enabled {
            if down {
                if !repeat && !self.toggle_held {
                    self.toggle();
                    self.toggle_held = true;
                }
                return ConsoleAction::Consumed;
            }
            if self.toggle_held || self.open {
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
            KeyCode::Escape if !repeat => self.close(),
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

    fn insert_text(&mut self, key: KeyCode, text: Option<&str>) {
        if self.mod_held {
            return;
        }
        let mut count = self.input.chars().count();
        if let Some(s) = text {
            for ch in s.chars().filter(|c| !c.is_control()) {
                if count >= MAX_INPUT_CHARS {
                    break;
                }
                self.input.push(ch);
                count += 1;
                self.history_cursor = None;
            }
        } else if count < MAX_INPUT_CHARS
            && let Some(ch) = key_to_ascii(key, self.shift_held)
        {
            self.input.push(ch);
            self.history_cursor = None;
        }
    }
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
