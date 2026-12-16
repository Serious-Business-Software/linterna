//! Developer console toggle, key capture, line editing, and Up/Down command history
//! (`Game::DEV_CONSOLE_KEY`, `CONSOLE_KEY`, `DevConsole::handle_key`).

use game::{ConfigError, DrawList, Game, Inputs, Shell, StateHasher, TickCtx, View};
use pong::Pong;
use runtime::console::{CONSOLE_KEY, ConsoleAction, DevConsole, MAX_HISTORY, MAX_OUTPUT_LINES};
use runtime::input::KeyCode;
use serde::Serialize;

#[derive(Clone, Debug, Default, Serialize)]
struct NoConsoleState;

struct NoConsoleGame;

impl Game for NoConsoleGame {
    type Config = ();
    type State = NoConsoleState;
    const NAME: &'static str = "no-console";
    const TICK_RATE: u32 = 60;
    const DEV_CONSOLE_KEY: bool = false;

    fn init(_config: &Self::Config, _seed: u32) -> Result<Self::State, ConfigError> {
        Ok(NoConsoleState)
    }
    fn tick(_state: &mut Self::State, _inputs: &Inputs, _ctx: &mut TickCtx) {}
    fn hash(_state: &Self::State, _h: &mut StateHasher) {}
    fn draw(_state: &Self::State, _out: &mut DrawList) {}
    fn view(_state: &Self::State) -> View {
        View {
            center: fixed::WorldPos::default(),
            half_height: fixed::Fx::from_int(10),
        }
    }
}

#[test]
fn dev_console_key_defaults_true_and_can_be_disabled_per_game() {
    assert_eq!(CONSOLE_KEY, KeyCode::Backquote);
    const { assert!(Pong::DEV_CONSOLE_KEY) };
    const { assert!(Shell::<Pong>::DEV_CONSOLE_KEY) };
    const { assert!(!NoConsoleGame::DEV_CONSOLE_KEY) };
    const { assert!(!Shell::<NoConsoleGame>::DEV_CONSOLE_KEY) };

    let mut disabled = DevConsole::for_game::<NoConsoleGame>();
    assert!(!disabled.key_enabled());
    assert_eq!(
        disabled.handle_key(KeyCode::Backquote, true, false, Some("`")),
        ConsoleAction::Ignored
    );
    assert!(!disabled.is_open());
}

#[test]
fn backquote_opens_captures_keys_edits_and_navigates_history() {
    let mut console = DevConsole::for_game::<Pong>();
    assert!(!console.is_open());
    assert_eq!(
        console.handle_key(KeyCode::KeyW, true, false, Some("w")),
        ConsoleAction::Ignored
    );

    // Backquote opens console without typing '`'.
    assert_eq!(
        console.handle_key(KeyCode::Backquote, true, false, Some("`")),
        ConsoleAction::Consumed
    );
    assert!(console.is_open());
    assert_eq!(console.input(), "");
    assert_eq!(
        console.handle_key(KeyCode::Backquote, false, false, None),
        ConsoleAction::Consumed
    );

    // While open, game keys are captured into the console.
    for (key, txt) in [
        (KeyCode::KeyH, "h"),
        (KeyCode::KeyA, "a"),
        (KeyCode::KeyS, "s"),
        (KeyCode::KeyH, "h"),
        (KeyCode::KeyX, "x"),
    ] {
        assert_eq!(
            console.handle_key(key, true, false, Some(txt)),
            ConsoleAction::Consumed
        );
    }
    assert_eq!(
        console.handle_key(KeyCode::Backspace, true, false, None),
        ConsoleAction::Consumed
    );
    assert_eq!(console.input(), "hash");
    assert_eq!(
        console.handle_key(KeyCode::Enter, true, false, None),
        ConsoleAction::Submit("hash".to_string())
    );
    assert_eq!(console.input(), "");

    // Physical-key fallback when `text` is `None`.
    for key in [KeyCode::KeyH, KeyCode::KeyE, KeyCode::KeyL, KeyCode::KeyP] {
        assert_eq!(
            console.handle_key(key, true, false, None),
            ConsoleAction::Consumed
        );
    }
    assert_eq!(
        console.handle_key(KeyCode::Enter, true, false, None),
        ConsoleAction::Submit("help".to_string())
    );

    // Draft preservation across Up/Down history navigation.
    console.handle_key(KeyCode::KeyO, true, false, Some("o"));
    assert_eq!(console.input(), "o");
    console.handle_key(KeyCode::ArrowUp, true, false, None);
    assert_eq!(console.input(), "help");
    console.handle_key(KeyCode::ArrowUp, true, false, None);
    assert_eq!(console.input(), "hash");
    console.handle_key(KeyCode::ArrowDown, true, false, None);
    assert_eq!(console.input(), "help");
    console.handle_key(KeyCode::ArrowDown, true, false, None);
    assert_eq!(console.input(), "o");

    // Escape closes console and returns input to the game.
    assert_eq!(
        console.handle_key(KeyCode::Escape, true, false, None),
        ConsoleAction::Consumed
    );
    assert!(!console.is_open());
    assert_eq!(
        console.handle_key(KeyCode::KeyW, true, false, Some("w")),
        ConsoleAction::Ignored
    );
}

#[test]
fn output_and_history_respect_fixed_bounds() {
    let mut console = DevConsole::new(true);
    console.open();
    for i in 0..(MAX_OUTPUT_LINES + 5) {
        console.push_output(format!("line-{i}"));
    }
    assert_eq!(console.output().len(), MAX_OUTPUT_LINES);
    assert_eq!(console.output().front().unwrap(), "line-5");

    for i in 0..(MAX_HISTORY + 4) {
        let cmd = format!("cmd{i}");
        console.handle_key(KeyCode::KeyA, true, false, Some(&cmd));
        let _ = console.handle_key(KeyCode::Enter, true, false, None);
    }
    assert_eq!(console.history().len(), MAX_HISTORY);
    assert_eq!(console.history().front().unwrap(), "cmd4");
}
