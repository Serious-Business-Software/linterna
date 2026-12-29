//! A desktop game can opt into on-demand tools and still has to ask for them (on-demand tools contract, rule 24).

use linterna::prelude::*;
use std::path::{Path, PathBuf};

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

fn play() -> linterna::Play<Quiet> {
    linterna::play::<Quiet>(NoConfig {})
}

/// A folder of its own for each call.
fn folder(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn files(dir: &Path) -> usize {
    std::fs::read_dir(dir).unwrap().count()
}

#[test]
fn a_game_has_no_tools_unless_it_asks_for_them() {
    let dir = folder("play_tools_none");
    let with_file = play().config_file(dir.join("config.json"));
    assert_eq!(with_file.tools_dir(), None);
    with_file.session().unwrap();
    let made = |name| dir.join(name).exists();
    assert!(!made("tools") && !made(".linterna"));
}

#[test]
fn the_tools_folder_is_used_in_enabled_builds_and_only_when_the_window_opens() {
    let dir = folder("play_tools_dir");
    let play = play().tools(&dir);
    let available = linterna::runtime::tool_panel::AVAILABLE;
    if cfg!(any(debug_assertions, feature = "tuning-tools")) {
        assert!(
            available,
            "debug builds and the facade feature must enable runtime tools"
        );
    }
    assert_eq!(play.tools_dir(), available.then_some(dir.as_path()));
    play.session().unwrap();
    assert_eq!(files(&dir), 0);
}
