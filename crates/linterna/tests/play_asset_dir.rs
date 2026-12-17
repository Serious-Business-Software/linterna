//! `Play::asset_dir` turns image and sound hot reload on in development builds whenever the folder exists (QW2-3c),
//! watching the packed atlas pages and the sound files the game's audio config names.

use linterna::prelude::*;
use linterna::runtime::asset_watch::AssetEvent;
use std::path::PathBuf;

#[derive(Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
struct NoConfig {}

struct Quiet;

impl Game for Quiet {
    type Config = NoConfig;
    type State = u32;
    const NAME: &'static str = "quiet";
    const TICK_RATE: u32 = 30;

    fn init(_config: &NoConfig, _seed: u32) -> Result<u32, ConfigError> {
        Ok(0)
    }
    fn tick(state: &mut u32, _inputs: &Inputs, _ctx: &mut TickCtx) {
        *state += 1;
    }
    fn hash(state: &u32, h: &mut StateHasher) {
        h.write_u32(*state);
    }
    fn draw(_state: &u32, _out: &mut DrawList) {}
    fn view(_state: &u32) -> View {
        View {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half_height: Fx::from_int(5),
        }
    }
}

#[test]
fn the_watch_is_on_for_a_folder_that_exists_and_follows_the_sounds() {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("play_asset_dir");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("sfx")).unwrap();
    assert!(linterna::play::<Quiet>(NoConfig {}).asset_watch().is_none());
    let missing = linterna::play::<Quiet>(NoConfig {}).asset_dir(dir.join("missing"));
    assert!(missing.asset_watch().is_none());

    let sounds = linterna::Sounds::new(r#"{"sounds": {"hit": "sfx/hit.wav"}}"#);
    let play = linterna::play::<Quiet>(NoConfig {})
        .sounds(sounds)
        .asset_dir(&dir);
    if !cfg!(debug_assertions) {
        assert!(
            play.asset_watch().is_none(),
            "release builds never watch assets"
        );
        return;
    }
    let mut watch = play.asset_watch().expect("on in a development build");
    assert_eq!(watch.dir(), dir.as_path());
    assert_eq!(watch.poll(), vec![]);
    std::fs::write(dir.join("sfx/hit.wav"), b"new hit").unwrap();
    assert_eq!(
        watch.poll(),
        vec![AssetEvent::Sound {
            name: "hit".into(),
            bytes: b"new hit".to_vec()
        }]
    );
}
