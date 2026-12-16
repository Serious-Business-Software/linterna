//! Web player developer tools: F3/F4 profiler view switching, Backquote console capture and
//! command execution on `ConsoleTarget::Web` (`trace` and `save-replay` report unavailable),
//! drawing onto a copy of the draw list, and unchanged session hashes.

use game::profile::ProfileClock;
use game::session::Session;
use game::{DrawList, Game, Inputs, Screen};
use pong::{Pong, PongConfig};
use runtime::console::DRAW_ID as CONSOLE_DRAW_ID;
use runtime::input::KeyCode;
use runtime::overlay::{FrameTimes, OverlayStats};
use runtime::profiler::PROFILER_DRAW_ID;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use web::dev_tools::WebDevTools;

struct StepClock(AtomicU64);

impl ProfileClock for StepClock {
    fn now_ns(&self) -> u64 {
        self.0.fetch_add(100_000, Ordering::Relaxed)
    }
}

#[test]
fn web_dev_tools_switch_profiler_view_and_run_web_console_commands() {
    let mut session = Session::<Pong>::new(PongConfig::default(), 3, 60).unwrap();
    let mut dev = WebDevTools::with_clock::<Pong>(Arc::new(StepClock(AtomicU64::new(0))));

    // Record one profiled tick and draw pass.
    dev.recorder.reset();
    let t = dev.recorder.enter("tick");
    session.step_profiled(&Inputs::default(), &mut dev.recorder);
    dev.recorder.exit(t);
    let d = dev.recorder.enter("draw");
    let mut game_list = DrawList::default();
    game_list.with_profiler(&mut dev.recorder, |out| Pong::draw(session.state(), out));
    dev.recorder.exit(d);
    let profile = dev.recorder.take_profile();
    dev.profiler
        .record_tick(session.tick_index(), 400_000, profile);

    let before_hash = session.hash();
    assert!(!dev.is_drawn());

    // Normal game keys pass through while closed.
    assert!(!dev.handle_key(Some(KeyCode::KeyW), true, false, Some("w"), false, &session));

    // F3 opens stats overlay; F4 switches to profiler view.
    assert!(dev.handle_key(Some(KeyCode::F3), true, false, None, false, &session));
    assert!(dev.handle_key(Some(KeyCode::F3), false, false, None, false, &session));
    assert!(dev.overlay.is_shown());
    assert!(!dev.overlay.is_profiler());

    assert!(dev.handle_key(Some(KeyCode::F4), true, false, None, false, &session));
    assert!(dev.handle_key(Some(KeyCode::F4), false, false, None, false, &session));
    assert!(dev.overlay.is_profiler());

    // Draw into an overlay copy: profiler panel appears with PROFILER_DRAW_ID.
    let mut frame_list = game_list.clone();
    dev.draw_into(
        &mut frame_list,
        OverlayStats::default(),
        FrameTimes::default(),
        Screen::LANDSCAPE.size,
    );
    assert!(frame_list.duplicate_ids().is_empty());
    assert!(
        frame_list
            .items()
            .iter()
            .any(|(id, _, _)| *id == PROFILER_DRAW_ID)
    );

    // Backquote opens console and captures keys, including unmapped keys (`None`).
    assert!(dev.handle_key(
        Some(KeyCode::Backquote),
        true,
        false,
        Some("`"),
        false,
        &session
    ));
    assert!(dev.handle_key(
        Some(KeyCode::Backquote),
        false,
        false,
        None,
        false,
        &session
    ));
    assert!(dev.console.is_open());
    assert!(dev.handle_key(None, true, false, None, false, &session));
    assert!(dev.handle_key(Some(KeyCode::KeyW), true, false, Some("w"), false, &session));
    assert!(dev.handle_key(Some(KeyCode::Backspace), true, false, None, false, &session));

    // Execute `hash`, `trace`, and `save-replay` through keyboard submission.
    for cmd in ["hash", "trace 5 t.json", "save-replay r.json"] {
        assert!(dev.handle_key(Some(KeyCode::KeyA), true, false, Some(cmd), false, &session));
        assert!(dev.handle_key(Some(KeyCode::Enter), true, false, None, false, &session));
    }
    let out: Vec<&str> = dev.console.output().iter().map(String::as_str).collect();
    assert!(out.iter().any(|l| l.contains(&before_hash.to_hex())));
    assert!(
        out.iter()
            .any(|l| l.contains("trace export is not available on the web"))
    );
    assert!(
        out.iter()
            .any(|l| l.contains("save-replay is not available on the web"))
    );

    // Console draws cleanly alongside profiler panel with zero duplicate ids.
    let mut with_console = game_list.clone();
    dev.draw_into(
        &mut with_console,
        OverlayStats::default(),
        FrameTimes::default(),
        Screen::LANDSCAPE.size,
    );
    assert!(with_console.duplicate_ids().is_empty());
    assert!(
        with_console
            .items()
            .iter()
            .any(|(id, _, _)| *id == PROFILER_DRAW_ID)
    );
    assert!(
        with_console
            .items()
            .iter()
            .any(|(id, _, _)| *id == CONSOLE_DRAW_ID)
    );

    // Backquote is ignored while an in-game UI text field is actively being edited.
    assert!(dev.handle_key(Some(KeyCode::Escape), true, false, None, false, &session));
    assert!(!dev.console.is_open());
    assert!(!dev.handle_key(
        Some(KeyCode::Backquote),
        true,
        false,
        Some("`"),
        true,
        &session
    ));
    assert!(!dev.console.is_open());

    assert_eq!(session.hash(), before_hash);
}
