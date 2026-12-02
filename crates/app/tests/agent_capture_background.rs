//! An agent capture uses the game's background: Lantern's unexplored void is black, Pong keeps the default slate.

use agent::{Engine, NoProgress, parse_command};
use serde_json::Value;

fn run(engine: &mut Engine, line: &str) -> Value {
    let cmd = parse_command(line).unwrap_or_else(|e| panic!("{line}: {e}"));
    let response = engine
        .execute(cmd, &NoProgress)
        .unwrap_or_else(|e| panic!("{line}: {e}"));
    serde_json::to_value(response).unwrap()
}

/// The RGBA pixel at (x, y) of the PNG at `path`.
fn pixel(path: &str, x: usize, y: usize) -> [u8; 4] {
    let decoder = png::Decoder::new(std::fs::File::open(path).unwrap());
    let mut reader = decoder.read_info().unwrap();
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).unwrap();
    assert_eq!(info.color_type, png::ColorType::Rgba);
    let i = (y * info.width as usize + x) * 4;
    [buf[i], buf[i + 1], buf[i + 2], buf[i + 3]]
}

#[test]
fn an_agent_capture_of_lantern_has_a_black_corner_and_pong_does_not() {
    let root = std::env::temp_dir().join(format!("linterna-agent-bg-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let mut engine = Engine::with_root(app::registry::agent_registry(), &root).unwrap();
    let mut corner = |game: &str| {
        let opened = run(
            &mut engine,
            &format!(r#"{{"command": "open", "game": "{game}", "seed": 1}}"#),
        );
        let session = opened["session"].as_str().unwrap().to_string();
        let captured = run(
            &mut engine,
            &format!(r#"{{"command": "capture", "session": "{session}", "size": [320, 180]}}"#),
        );
        pixel(captured["path"].as_str().unwrap(), 316, 176)
    };
    let dark = corner("lantern");
    assert!(
        dark[0] <= 12 && dark[1] <= 12 && dark[2] <= 14,
        "lantern corner {dark:?}"
    );
    let slate = corner("pong");
    assert!(
        slate[0] > 40 && slate[2] > slate[0],
        "pong corner {slate:?}"
    );
    let _ = std::fs::remove_dir_all(&root);
}
