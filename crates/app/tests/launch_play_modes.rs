//! `linterna play` opens a launch game's profile only on live play (E4 rule 9, review fix): playing a replay back
//! or running under the shell never reads, sets aside or writes it. And a runner's UI drops its session state when
//! a new session starts (rule 16).

use app::game_cmd::{Common, PlayMode, play_driver};
use game::launch::LaunchContext;
use game::{ConfigError, DrawList, Fx, Game, Inputs, StateHasher, TickCtx, View, WorldPos};
use std::path::PathBuf;

struct Kept;

impl Game for Kept {
    type Config = u32;
    type State = u32;
    const NAME: &'static str = "kept";
    const TICK_RATE: u32 = 60;
    const LAUNCH_CONTEXT: bool = true;

    fn init(config: &u32, seed: u32) -> Result<u32, ConfigError> {
        Kept::init_launched(config, seed, &LaunchContext::default())
    }

    fn init_launched(config: &u32, _: u32, _: &LaunchContext) -> Result<u32, ConfigError> {
        Ok(*config)
    }

    fn tick(_: &mut u32, _: &Inputs, _: &mut TickCtx) {}

    fn hash(state: &u32, h: &mut StateHasher) {
        h.write_u32(*state);
    }

    fn draw(_: &u32, _: &mut DrawList) {}

    fn view(_: &u32) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::ONE,
        }
    }
}

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn only_live_play_opens_the_profile() {
    let dir =
        Scratch(std::env::temp_dir().join(format!("linterna-play-modes-{}", std::process::id())));
    std::fs::create_dir_all(dir.0.join("saves")).unwrap();
    let profile = dir.0.join("saves/linterna-profile-kept.json");
    std::fs::write(&profile, "{not a profile").unwrap();
    let common = Common {
        config: Some(dir.0.join("kept.json")),
        sets: Vec::new(),
        seed: 4,
    };
    for mode in [PlayMode::Replay, PlayMode::Shell] {
        assert!(
            play_driver::<Kept>(&common, mode).is_none(),
            "{mode:?} built a driver"
        );
        assert_eq!(
            std::fs::read_to_string(&profile).unwrap(),
            "{not a profile",
            "{mode:?} touched the save"
        );
    }
    let mut driver =
        play_driver::<Kept>(&common, PlayMode::Live).expect("live play of a launch game");
    assert!(
        !profile.exists(),
        "live play sets the unreadable save aside"
    );
    assert!(
        dir.0
            .join("saves/linterna-profile-kept-unreadable.json")
            .exists()
    );
    assert_eq!(
        (driver.next_launch(0).0, driver.next_launch(0).0),
        (4, 4),
        "--seed for every session"
    );
}

#[test]
fn a_new_session_drops_the_runners_ui_state() {
    let host = ui::Host::new(ui::Theme::default(), None, ui::UiEnv::headless(), 60);
    let mut runner_ui = runtime::runner_ui::RunnerUi::new(host, [1280, 720]);
    assert_eq!(runner_ui.new_session(), None, "nothing was being edited");
    assert!(!runner_ui.shows());
}
