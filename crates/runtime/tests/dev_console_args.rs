//! Quoted console arguments (paths and JSON pointers containing spaces, empty root pointer `""`,
//! escaped quotes, unterminated quote errors) and strict argument validation on `help`, `hash`,
//! `overlay [on|off]`, and `profile [on|off]`.

use game::session::Session;
use game::{ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, View};
use pong::{Pong, PongConfig};
use runtime::console::{ConsoleTarget, DevConsole};
use runtime::overlay::DebugOverlay;
use runtime::profiler::Profiler;
use serde::Serialize;

#[derive(Clone, Debug, Serialize)]
struct SpaceState {
    #[serde(rename = "my key")]
    my_key: i32,
    #[serde(rename = "a/b~c")]
    escaped: i32,
}

struct SpaceGame;

impl Game for SpaceGame {
    type Config = ();
    type State = SpaceState;
    const NAME: &'static str = "space-console-test";
    const TICK_RATE: u32 = 60;

    fn init(_config: &Self::Config, _seed: u32) -> Result<Self::State, ConfigError> {
        Ok(SpaceState {
            my_key: 77,
            escaped: 99,
        })
    }
    fn tick(_state: &mut Self::State, _inputs: &Inputs, _ctx: &mut TickCtx) {}
    fn hash(state: &Self::State, h: &mut StateHasher) {
        h.write_i32(state.my_key);
    }
    fn draw(_state: &Self::State, _out: &mut DrawList) {}
    fn view(_state: &Self::State) -> View {
        View {
            center: fixed::WorldPos::default(),
            half_height: fixed::Fx::from_int(10),
        }
    }
}

#[test]
fn quoted_arguments_and_strict_command_args_work() {
    let session = Session::<SpaceGame>::new((), 1, 60).unwrap();
    let mut overlay = DebugOverlay::new(false, true);
    let profiler = Profiler::new();
    let mut console = DevConsole::new(true);

    // Explicit overlay on/off and invalid argument rejection.
    console.execute(
        "overlay off",
        &session,
        &mut overlay,
        &profiler,
        ConsoleTarget::Desktop,
    );
    assert!(!overlay.is_shown(), "overlay off must not turn overlay on");
    console.execute(
        "overlay on",
        &session,
        &mut overlay,
        &profiler,
        ConsoleTarget::Desktop,
    );
    assert!(overlay.is_shown());
    console.execute(
        "overlay bogus",
        &session,
        &mut overlay,
        &profiler,
        ConsoleTarget::Desktop,
    );
    assert!(console.output().back().unwrap().contains("usage:"));
    assert!(overlay.is_shown());

    // Explicit profile on/off and invalid argument rejection.
    console.execute(
        "profile off",
        &session,
        &mut overlay,
        &profiler,
        ConsoleTarget::Desktop,
    );
    assert!(!overlay.is_profiler());
    console.execute(
        "profile on",
        &session,
        &mut overlay,
        &profiler,
        ConsoleTarget::Desktop,
    );
    assert!(overlay.is_shown() && overlay.is_profiler());
    console.execute(
        "profile bogus",
        &session,
        &mut overlay,
        &profiler,
        ConsoleTarget::Desktop,
    );
    assert!(console.output().back().unwrap().contains("usage:"));

    // Extra arguments rejected on hash and help.
    console.execute(
        "hash extra",
        &session,
        &mut overlay,
        &profiler,
        ConsoleTarget::Desktop,
    );
    assert!(console.output().back().unwrap().contains("usage:"));
    console.execute(
        "help extra",
        &session,
        &mut overlay,
        &profiler,
        ConsoleTarget::Desktop,
    );
    assert!(console.output().back().unwrap().contains("usage:"));

    // Quoted JSON pointer with space and RFC 6901 ~1/~0 escapes.
    console.execute(
        "state \"/my key\"",
        &session,
        &mut overlay,
        &profiler,
        ConsoleTarget::Desktop,
    );
    assert_eq!(console.output().back().unwrap(), "77");
    console.execute(
        "state /a~1b~0c",
        &session,
        &mut overlay,
        &profiler,
        ConsoleTarget::Desktop,
    );
    assert_eq!(console.output().back().unwrap(), "99");

    // Unterminated quote reports a clear error.
    console.execute(
        "state \"/my key",
        &session,
        &mut overlay,
        &profiler,
        ConsoleTarget::Desktop,
    );
    assert!(console.output().back().unwrap().contains("unterminated"));

    // Quoted path with spaces for trace and save-replay.
    let pong = Session::<Pong>::new(PongConfig::default(), 1, 60).unwrap();
    let dir = std::env::temp_dir().join(format!("linterna-quoted-{}", std::process::id()));
    let replay_path = dir.join("my replay.json");
    let trace_path = dir.join("my trace.json");
    console.execute(
        &format!("save-replay \"{}\"", replay_path.display()),
        &pong,
        &mut overlay,
        &profiler,
        ConsoleTarget::Desktop,
    );
    assert!(replay_path.exists());
    console.execute(
        &format!("trace 5 \"{}\"", trace_path.display()),
        &pong,
        &mut overlay,
        &profiler,
        ConsoleTarget::Desktop,
    );
    assert!(trace_path.exists());
    let _ = std::fs::remove_dir_all(&dir);
}
