//! Capture parity (UI contract, Fixed rule 17): `linterna game-capture`, an F9 bug report's screenshot and the agent's
//! `capture` draw a game's widgets from the same tree, layout and theme, settled as a capture shows them, so all
//! three give the same pixels; and the widgets are really drawn (an open dialog's scrim darkens the board).

use agent::{Command, Engine, NoProgress, Registry, Response, entry, parse_command};
use game::session::Session;
use game::{Inputs, UiAction, WidgetId};
use render::readback::RgbaImage;
use samples::tactics::{END_TURN, Tactics, TacticsConfig, pick};
use std::path::PathBuf;

const SIZE: [u32; 2] = [640, 360];

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("captures_settled_ui")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn activate(s: &mut Session<Tactics>, id: WidgetId) {
    s.step(&Inputs {
        ui: Some(UiAction::Activate(id)),
        ..Inputs::default()
    });
    assert_eq!(s.ui_rejection(), None);
}

fn read_png(path: &std::path::Path) -> RgbaImage {
    let decoder = png::Decoder::new(std::fs::File::open(path).unwrap());
    let mut reader = decoder.read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut pixels).unwrap();
    assert_eq!(info.color_type, png::ColorType::Rgba, "{}", path.display());
    pixels.truncate(info.buffer_size());
    RgbaImage {
        width: info.width,
        height: info.height,
        pixels,
    }
}

/// The agent's capture of the same inputs, read back from its PNG.
fn agent_capture(actions: &[WidgetId], dir: &std::path::Path) -> RgbaImage {
    let registry = Registry {
        entries: vec![entry::<Tactics>("{}", "tactics")],
    };
    let mut e = Engine::new(registry);
    let open = parse_command(r#"{"command": "open", "game": "tactics", "seed": 1}"#).unwrap();
    e.execute(open, &NoProgress).unwrap();
    for id in actions {
        let json = format!(
            r#"{{"command": "step", "session": "s1", "ticks": 1, "inputs": {{"players": [{{}}], "ui": {{"activate": {}}}}}}}"#,
            id.0
        );
        e.execute(parse_command(&json).unwrap(), &NoProgress)
            .unwrap();
    }
    let capture = Command::Capture {
        session: "s1".into(),
        dir: Some(dir.to_path_buf()),
        size: SIZE,
    };
    let Response::Captured { path, .. } = e.execute(capture, &NoProgress).unwrap() else {
        panic!("not a capture answer")
    };
    read_png(&path)
}

#[test]
fn game_capture_bug_reports_and_the_agent_draw_the_same_ui() {
    let actions = [pick(0), END_TURN];
    let mut s = Session::<Tactics>::new(TacticsConfig::default(), 1, 30).unwrap();
    for id in actions {
        activate(&mut s, id);
    }
    let game_capture = app::game_cmd::capture_image(&s, SIZE).unwrap();
    let dir = scratch("parity");
    let report = runtime::bug_report::save(&s, &dir).unwrap();
    let mut shots = runtime::screenshot::Screenshots::for_game::<Tactics>(None).unwrap();
    let shot = shots
        .image(&s, runtime::bug_report::SCREENSHOT_SIZE)
        .unwrap();
    // The report's screenshot is the F9 path's image, which at the capture size is game-capture's.
    assert!(read_png(&report.join("screenshot.png")).pixels == shot.pixels);
    assert!(shots.image(&s, SIZE).unwrap().pixels == game_capture.pixels);
    let agent = agent_capture(&actions, &dir);
    assert!(
        agent.pixels == game_capture.pixels,
        "the agent's capture differs"
    );
}

#[test]
fn the_dialog_is_drawn_settled_over_the_board() {
    let mut s = Session::<Tactics>::new(TacticsConfig::default(), 1, 30).unwrap();
    activate(&mut s, pick(0));
    let before = app::game_cmd::capture_image(&s, SIZE).unwrap();
    activate(&mut s, END_TURN);
    let after = app::game_cmd::capture_image(&s, SIZE).unwrap();
    // The top right corner, clear of the board and the panels, is under the dialog's scrim and darker.
    let [r0, g0, b0, _] = before.pixel(600, 40);
    let [r1, g1, b1, _] = after.pixel(600, 40);
    assert!(
        r1 < r0 && g1 < g0 && b1 <= b0,
        "{:?} {:?}",
        [r0, g0, b0],
        [r1, g1, b1]
    );
    // Drawn settled: the same capture taken twice is identical (no tween is caught half way).
    assert!(app::game_cmd::capture_image(&s, SIZE).unwrap().pixels == after.pixels);
}
