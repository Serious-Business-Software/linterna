//! Regression tests for console input and output hardening: Shift+Backquote typing '~', Escape
//! release/repeat consumption, independent modifier tracking plus Super/Cmd suppression, passive
//! key release sync, multi-line output splitting, and linear-time truncation of huge lines.

use game::session::Session;
use game::{ConfigError, DrawItem, DrawList, Game, Inputs, Screen, StateHasher, TickCtx, View};
use runtime::console::{ConsoleAction, ConsoleTarget, DevConsole, MAX_OUTPUT_LINE_CHARS};
use runtime::input::KeyCode;
use runtime::overlay::DebugOverlay;
use runtime::profiler::Profiler;
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
struct BlobState {
    blob: String,
}

struct BlobGame;

impl Game for BlobGame {
    type Config = ();
    type State = BlobState;
    const NAME: &'static str = "blob-console-test";
    const TICK_RATE: u32 = 60;

    fn init(_config: &Self::Config, _seed: u32) -> Result<Self::State, ConfigError> {
        Ok(BlobState {
            blob: "x".repeat(50_000),
        })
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
fn shift_backquote_types_tilde_and_escape_consumes_release_and_repeats() {
    let mut console = DevConsole::new(true);
    assert_eq!(
        console.handle_key(KeyCode::Backquote, true, false, Some("`")),
        ConsoleAction::Consumed
    );
    assert_eq!(
        console.handle_key(KeyCode::Backquote, false, false, None),
        ConsoleAction::Consumed
    );
    assert!(console.is_open());

    // Both Shifts pressed, releasing left Shift keeps right Shift active.
    console.handle_key(KeyCode::ShiftLeft, true, false, None);
    console.handle_key(KeyCode::ShiftRight, true, false, None);
    console.handle_key(KeyCode::ShiftLeft, false, false, None);
    assert_eq!(
        console.handle_key(KeyCode::Backquote, true, false, Some("~")),
        ConsoleAction::Consumed
    );
    assert!(console.is_open());
    assert_eq!(console.input(), "~");
    assert_eq!(
        console.handle_key(KeyCode::Backquote, true, false, None),
        ConsoleAction::Consumed
    );
    assert_eq!(console.input(), "~~");
    console.handle_key(KeyCode::ShiftRight, false, false, None);

    // Super/Cmd suppresses typing.
    console.set_super_held(true);
    console.handle_key(KeyCode::KeyA, true, false, Some("a"));
    assert_eq!(console.input(), "~~");
    console.set_super_held(false);

    // Ctrl+Backquote does not close the console.
    console.handle_key(KeyCode::ControlLeft, true, false, None);
    console.handle_key(KeyCode::Backquote, true, false, None);
    assert!(console.is_open());
    console.handle_key(KeyCode::ControlLeft, false, false, None);

    // Escape closes and consumes repeats plus its matching release.
    assert_eq!(
        console.handle_key(KeyCode::Escape, true, false, None),
        ConsoleAction::Consumed
    );
    assert!(!console.is_open());
    assert_eq!(
        console.handle_key(KeyCode::Escape, true, true, None),
        ConsoleAction::Consumed
    );
    assert_eq!(
        console.handle_key(KeyCode::Escape, false, false, None),
        ConsoleAction::Consumed
    );
    assert_eq!(
        console.handle_key(KeyCode::Escape, true, false, None),
        ConsoleAction::Ignored
    );

    // Passive sync clears deferred toggle/escape releases and held modifiers while bypassed.
    console.handle_key(KeyCode::Backquote, true, false, Some("`"));
    assert!(console.is_open());
    console.close();
    assert!(console.sync_passive_key(KeyCode::Backquote, false));
    assert!(!console.sync_passive_key(KeyCode::Backquote, false));
}

#[test]
fn multiline_and_huge_output_are_split_and_capped() {
    let mut console = DevConsole::new(true);
    console.open();
    console.push_output("first\r\nsecond\nthird");
    let stored: Vec<&str> = console.output().iter().map(String::as_str).collect();
    assert_eq!(stored, vec!["first", "second", "third"]);

    let session = Session::<BlobGame>::new((), 1, 60).unwrap();
    let mut overlay = DebugOverlay::new(false, true);
    let profiler = Profiler::new();
    console.execute(
        "state /blob",
        &session,
        &mut overlay,
        &profiler,
        ConsoleTarget::Desktop,
    );
    let last = console.output().back().unwrap();
    assert!(last.chars().count() <= MAX_OUTPUT_LINE_CHARS);
    assert!(last.ends_with("..."));

    let mut list = DrawList::default();
    console.draw_on(&mut list, Screen::PORTRAIT.size);
    for (_, _, item) in list.items() {
        if let DrawItem::Text { text, .. } = item {
            assert!(!text.contains('\n'));
            assert!(!text.contains('\r'));
        }
    }
}
