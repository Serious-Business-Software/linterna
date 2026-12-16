//! Built-in runner-side developer console commands (`help`, `overlay`, `profile`, `hash`,
//! `state <json-pointer>`, `trace <ticks> <path>`, `save-replay <path>`) on Desktop and Web.

use game::Inputs;
use game::profile::{ScopeSample, TickProfile};
use game::replay::{load_game_replay, verify};
use game::session::Session;
use pong::{Pong, PongConfig};
use runtime::console::{ConsoleTarget, DevConsole};
use runtime::overlay::DebugOverlay;
use runtime::profiler::Profiler;

#[test]
fn built_in_commands_work_and_never_mutate_game_state() {
    let mut session = Session::<Pong>::new(PongConfig::default(), 9, 60).unwrap();
    for _ in 0..15 {
        session.step(&Inputs::default());
    }
    let before_hash = session.hash();
    let before_tick = session.tick_index();

    let mut profiler = Profiler::with_window(10);
    profiler.record_tick(
        before_tick,
        400_000,
        TickProfile {
            scopes: vec![ScopeSample {
                name: "tick",
                parent: None,
                depth: 0,
                start_ns: 100_000,
                duration_ns: 400_000,
            }],
            dropped: 0,
        },
    );

    let mut overlay = DebugOverlay::new(false, true);
    let mut console = DevConsole::for_game::<Pong>();

    // help
    console.execute(
        "help",
        &session,
        &mut overlay,
        &profiler,
        ConsoleTarget::Desktop,
    );
    let help = console.output().back().unwrap();
    for cmd in [
        "help",
        "overlay",
        "profile",
        "hash",
        "state",
        "trace",
        "save-replay",
    ] {
        assert!(help.contains(cmd), "help missing {cmd}: {help}");
    }

    // overlay toggle
    console.execute(
        "overlay",
        &session,
        &mut overlay,
        &profiler,
        ConsoleTarget::Desktop,
    );
    assert!(overlay.is_shown());
    assert!(!overlay.is_profiler());
    console.execute(
        "overlay",
        &session,
        &mut overlay,
        &profiler,
        ConsoleTarget::Desktop,
    );
    assert!(!overlay.is_shown());

    // profile opens overlay into profiler view when hidden, then switches back to stats
    console.execute(
        "profile",
        &session,
        &mut overlay,
        &profiler,
        ConsoleTarget::Desktop,
    );
    assert!(overlay.is_shown());
    assert!(overlay.is_profiler());
    console.execute(
        "profile",
        &session,
        &mut overlay,
        &profiler,
        ConsoleTarget::Desktop,
    );
    assert!(overlay.is_shown());
    assert!(!overlay.is_profiler());

    // hash shows tick and full 16-hex hash
    console.execute(
        "hash",
        &session,
        &mut overlay,
        &profiler,
        ConsoleTarget::Desktop,
    );
    let hash_line = console.output().back().unwrap();
    assert!(hash_line.contains(&format!("tick {before_tick}")));
    assert!(hash_line.contains(&before_hash.to_hex()));

    // state <json-pointer>
    console.execute(
        "state /scores/0",
        &session,
        &mut overlay,
        &profiler,
        ConsoleTarget::Desktop,
    );
    assert_eq!(console.output().back().unwrap(), "0");

    console.execute(
        "state \"\"",
        &session,
        &mut overlay,
        &profiler,
        ConsoleTarget::Desktop,
    );
    assert!(console.output().back().unwrap().contains("\"scores\""));

    console.execute(
        "state /missing",
        &session,
        &mut overlay,
        &profiler,
        ConsoleTarget::Desktop,
    );
    assert!(console.output().back().unwrap().contains("no value"));

    console.execute(
        "state badpointer",
        &session,
        &mut overlay,
        &profiler,
        ConsoleTarget::Desktop,
    );
    assert!(
        console
            .output()
            .back()
            .unwrap()
            .contains("must start with '/'")
    );

    console.execute(
        "state /~2",
        &session,
        &mut overlay,
        &profiler,
        ConsoleTarget::Desktop,
    );
    assert!(console.output().back().unwrap().contains("invalid escape"));

    // trace and save-replay on desktop write valid files
    let dir = std::env::temp_dir().join(format!("linterna-console-cmd-{}", std::process::id()));
    let trace_path = dir.join("out.trace.json");
    let replay_path = dir.join("out.replay.json");

    console.execute(
        &format!("trace 0 {}", trace_path.display()),
        &session,
        &mut overlay,
        &profiler,
        ConsoleTarget::Desktop,
    );
    assert!(!trace_path.exists());
    assert!(console.output().back().unwrap().contains("at least 1"));

    console.execute(
        &format!("trace 5 {}", trace_path.display()),
        &session,
        &mut overlay,
        &profiler,
        ConsoleTarget::Desktop,
    );
    assert!(trace_path.exists());
    let trace_val: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&trace_path).unwrap()).unwrap();
    assert_eq!(trace_val["traceEvents"].as_array().unwrap().len(), 1);

    console.execute(
        &format!("save-replay {}", replay_path.display()),
        &session,
        &mut overlay,
        &profiler,
        ConsoleTarget::Desktop,
    );
    assert!(replay_path.exists());
    let loaded = load_game_replay(&std::fs::read_to_string(&replay_path).unwrap()).unwrap();
    assert_eq!(verify::<Pong>(&loaded).unwrap(), None);

    // Resumed session refuses save-replay cleanly.
    let resumed = Session::<Pong>::resume(
        session.config_json().clone(),
        session.seed(),
        session.tick_index(),
        session.state().clone(),
        60,
    )
    .unwrap();
    let resumed_path = dir.join("resumed.replay.json");
    console.execute(
        &format!("save-replay {}", resumed_path.display()),
        &resumed,
        &mut overlay,
        &profiler,
        ConsoleTarget::Desktop,
    );
    assert!(!resumed_path.exists());
    assert!(
        console
            .output()
            .back()
            .unwrap()
            .contains("save-replay failed")
    );

    // Web target reports file commands unavailable without writing.
    let web_trace = dir.join("web-trace.json");
    console.execute(
        &format!("trace 5 {}", web_trace.display()),
        &session,
        &mut overlay,
        &profiler,
        ConsoleTarget::Web,
    );
    assert!(!web_trace.exists());
    assert!(
        console
            .output()
            .back()
            .unwrap()
            .contains("not available on the web")
    );

    let web_replay = dir.join("web-replay.json");
    console.execute(
        &format!("save-replay {}", web_replay.display()),
        &session,
        &mut overlay,
        &profiler,
        ConsoleTarget::Web,
    );
    assert!(!web_replay.exists());
    assert!(
        console
            .output()
            .back()
            .unwrap()
            .contains("not available on the web")
    );

    // Unknown command reports an error.
    console.execute(
        "spawn 10",
        &session,
        &mut overlay,
        &profiler,
        ConsoleTarget::Desktop,
    );
    assert!(console.output().back().unwrap().contains("unknown command"));

    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(session.hash(), before_hash);
    assert_eq!(session.tick_index(), before_tick);
}
