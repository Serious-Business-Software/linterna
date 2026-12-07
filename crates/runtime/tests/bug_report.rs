//! A bug report holds the run's replay, its state and a README, in a folder named for the game and tick (F-94).

use game::Inputs;
use game::session::Session;
use pong::Pong;
use render::readback::RgbaImage;
use runtime::bug_report::{REPORT_KEY, write};

fn session(ticks: u32) -> Session<Pong> {
    let config = serde_json::from_str(include_str!("../../pong/pong.json")).unwrap();
    let mut session = Session::<Pong>::from_json(config, 3, 60).unwrap();
    for _ in 0..ticks {
        session.step(&Inputs::default());
    }
    session
}

#[test]
fn a_report_replays_to_the_same_tick_and_hash() {
    let dir = std::env::temp_dir().join(format!("linterna-bug-report-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let run = session(75);
    let folder = write(&run, &dir, None).unwrap();
    assert_eq!(folder, dir.join("pong-t75"));
    let replay = game::replay::load_game_replay(
        &std::fs::read_to_string(folder.join("replay.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(replay.inputs.len(), 75);
    assert_eq!(replay.seed, 3);
    assert_eq!(replay.hashes.last().unwrap(), &run.hash().to_hex());
    let state: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(folder.join("state.json")).unwrap()).unwrap();
    assert_eq!(state, run.state_json().unwrap());
    let readme = std::fs::read_to_string(folder.join("README.txt")).unwrap();
    assert!(
        readme.contains("linterna play pong --replay replay.json"),
        "{readme}"
    );
    assert!(!folder.join("screenshot.png").exists());

    let image = RgbaImage {
        width: 2,
        height: 1,
        pixels: vec![255; 8],
    };
    let second = write(&run, &dir, Some(&image)).unwrap();
    assert_eq!(second, dir.join("pong-t75-2"));
    assert!(second.join("screenshot.png").exists());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_report_key_is_f9() {
    assert_eq!(REPORT_KEY, winit::keyboard::KeyCode::F9);
}
