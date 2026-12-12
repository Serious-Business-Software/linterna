//! QW-2c: `Play::run` with `LINTERNA_CLIP` set writes the clip a `ClipRequest` names instead of opening a window;
//! `cargo xtask clip` sets it. This checks the request itself, as JSON in the form xtask writes.

use linterna::prelude::*;
use linterna::{CLIP_ENV, ClipRequest};

/// A counter that draws nothing but its background.
struct Count;

impl Game for Count {
    type Config = u32;
    type State = u32;
    const NAME: &'static str = "count";
    const TICK_RATE: u32 = 30;

    fn init(config: &u32, _seed: u32) -> Result<u32, ConfigError> {
        Ok(*config)
    }

    fn tick(state: &mut u32, _: &Inputs, _: &mut TickCtx) {
        *state += 1;
    }

    fn hash(state: &u32, h: &mut StateHasher) {
        h.write_u32(*state);
    }

    fn draw(_: &u32, _: &mut DrawList) {}

    fn view(_: &u32) -> View {
        View {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half_height: Fx::from_int(10),
        }
    }
}

fn setup(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "linterna-clip-request-{}-{tag}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut session = Session::<Count>::new(0, 1, 10).unwrap();
    for _ in 0..6 {
        session.step(&Inputs::default());
    }
    let replay = serde_json::to_string(&session.record()).unwrap();
    std::fs::write(dir.join("run.json"), replay).unwrap();
    dir
}

fn request(dir: &std::path::Path, out: &str, png: bool) -> ClipRequest {
    let json = serde_json::json!({
        "replay": dir.join("run.json"),
        "spec": { "from": 0, "to": 6, "every": 3, "size": [64, 36] },
        "out": dir.join(out),
        "png": png,
    });
    serde_json::from_value(json).expect("xtask's JSON form")
}

#[test]
fn the_variable_is_the_one_xtask_sets() {
    assert_eq!(CLIP_ENV, "LINTERNA_CLIP");
}

#[test]
fn a_request_writes_a_gif() {
    let dir = setup("gif");
    let said = request(&dir, "run.gif", false).run::<Count>().unwrap();
    assert_eq!(
        said,
        format!("wrote 3 frames to {}", dir.join("run.gif").display())
    );
    assert!(
        std::fs::read(dir.join("run.gif"))
            .unwrap()
            .starts_with(b"GIF89a")
    );
}

#[test]
fn a_png_request_writes_a_folder() {
    let dir = setup("png");
    request(&dir, "frames", true).run::<Count>().unwrap();
    let mut names: Vec<_> = std::fs::read_dir(dir.join("frames"))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert_eq!(
        names,
        ["tick-000000.png", "tick-000003.png", "tick-000006.png"]
    );
}

#[test]
fn a_missing_replay_is_an_error() {
    let dir = setup("missing");
    let mut bad = request(&dir, "x.gif", false);
    bad.replay = dir.join("nope.json");
    assert!(bad.run::<Count>().is_err());
}
