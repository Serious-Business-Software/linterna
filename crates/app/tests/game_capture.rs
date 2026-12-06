use app::game_cmd::{Common, GameCommand, capture_image, session_at};
use app::registry;
use pong::Pong;

const DEFAULT: &str = include_str!("../../pong/pong.json");

fn bots() -> Common {
    Common {
        sets: vec!["/p1=\"bot\"".into(), "/p2=\"bot\"".into()],
        seed: 1,
        ..Common::default()
    }
}

fn temp(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("{}-{name}", std::process::id()))
}

#[test]
fn a_capture_shows_paddles_ball_and_scores() {
    let session = session_at::<Pong>(DEFAULT, &bots(), 300).unwrap();
    let image = capture_image(&session, [640, 360]).unwrap();
    let find = |xs: std::ops::Range<u32>, ys: std::ops::Range<u32>, f: &dyn Fn([u8; 4]) -> bool| {
        ys.clone().any(|y| xs.clone().any(|x| f(image.pixel(x, y))))
    };
    let white = |p: [u8; 4]| p[0] > 220 && p[1] > 220 && p[2] > 220;
    let yellow = |p: [u8; 4]| p[0] > 200 && p[1] > 180 && p[2] < 140;
    assert!(find(10..30, 0..360, &white), "left paddle");
    assert!(find(610..630, 0..360, &white), "right paddle");
    assert!(find(0..640, 0..360, &yellow), "ball");
    assert!(find(190..250, 5..60, &white), "left score");
    assert!(find(390..450, 5..60, &white), "right score");
}

#[test]
fn the_capture_command_writes_a_png_and_prints_the_hash() {
    let out = temp("pong.png");
    let cmd = GameCommand::Capture {
        common: bots(),
        tick: 50,
        out: out.clone(),
        size: [320, 180],
    };
    let json = registry::run_command("pong", cmd).unwrap().unwrap();
    assert_eq!(json["game"], "pong");
    assert_eq!(json["path"], out.display().to_string());
    assert!(std::fs::metadata(&out).unwrap().len() > 100);
    let _ = std::fs::remove_file(out);
}
