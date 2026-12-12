//! A launch game played with `linterna::play` gets its profile from the saves folder, the capabilities it was
//! given and a fresh seed per session unless one was set; any other game gets no driver and plays as before (E4).
//! The runner's parts that need no window are checked here too: `ConfigWatch::poll_config` and
//! `LiveSession::from_session`.

use linterna::game::launch::{Capabilities, LaunchContext, Microphone};
use linterna::prelude::*;
use linterna::runtime::config::{Common, ConfigWatch};
use linterna::runtime::launch::{DeviceClock, LiveSession, SlotProfile};
use serde_json::json;
use std::path::PathBuf;

/// Counts the runs a profile has seen; ACTION saves.
struct Runs;

impl Game for Runs {
    type Config = u32;
    type State = (u32, u64);
    const NAME: &'static str = "runs";
    const TICK_RATE: u32 = 60;
    const LAUNCH_CONTEXT: bool = true;

    fn init(config: &u32, seed: u32) -> Result<(u32, u64), ConfigError> {
        Runs::init_launched(config, seed, &LaunchContext::default())
    }

    fn init_launched(c: &u32, _: u32, l: &LaunchContext) -> Result<(u32, u64), ConfigError> {
        let runs = l.profile.as_ref().and_then(|p| p.as_u64()).unwrap_or(0);
        Ok((*c, runs))
    }

    fn tick(state: &mut (u32, u64), inputs: &Inputs, ctx: &mut TickCtx) {
        if inputs.players[0].buttons & buttons::ACTION != 0 {
            state.1 += 1;
            ctx.save_profile();
        }
    }

    fn hash(state: &(u32, u64), h: &mut StateHasher) {
        h.write_u32(state.0);
        h.write_u32(state.1 as u32);
    }

    fn draw(_: &(u32, u64), _: &mut DrawList) {}

    fn view(_: &(u32, u64)) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::ONE,
        }
    }

    fn profile(state: &(u32, u64)) -> Option<serde_json::Value> {
        Some(json!(state.1))
    }
}

/// The same game without launch contexts.
struct Plain;

impl Game for Plain {
    type Config = u32;
    type State = u32;
    const NAME: &'static str = "plain";
    const TICK_RATE: u32 = 60;

    fn init(config: &u32, _: u32) -> Result<u32, ConfigError> {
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

impl Scratch {
    fn new(name: &str) -> Scratch {
        let dir = std::env::temp_dir().join(format!("linterna-play-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Scratch(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

type Live = LiveSession<Runs, SlotProfile, DeviceClock>;

fn action() -> Inputs {
    let mut inputs = Inputs::default();
    inputs.players[0].buttons = buttons::ACTION;
    inputs
}

#[test]
fn a_launch_game_keeps_its_profile_in_the_saves_folder() {
    let saves = Scratch::new("profile");
    let play = || linterna::play::<Runs>(3).progress_saves(Some(saves.0.clone()));
    let session = play().session().unwrap();
    let mut live = Live::from_session(session, play().launch_driver(), 60).unwrap();
    assert_eq!(live.session().launch().unwrap().profile, None);
    live.step(&action());
    live.step(&action());
    assert!(saves.0.join("linterna-profile-runs.json").exists());
    let session = play().session().unwrap();
    let live = Live::from_session(session, play().launch_driver(), 60).unwrap();
    assert_eq!(
        *live.session().state(),
        (3, 2),
        "the config and the saved profile"
    );
    assert!(live.session().launch().unwrap().date.is_some());
}

#[test]
fn capabilities_and_seeds_reach_each_context() {
    let saves = Scratch::new("seeds");
    let caps = Capabilities {
        motion: true,
        haptic_patterns: true,
        microphone: Microphone::Granted,
    };
    let play = linterna::play::<Runs>(0).progress_saves(Some(saves.0.clone()));
    let mut driver = play.capabilities(caps).launch_driver().unwrap();
    let (first, context) = driver.next_launch(2);
    assert_eq!((context.capabilities, context.entry), (caps, 2));
    let (second, _) = driver.next_launch(0);
    assert_ne!(first, second, "a fresh seed for each session by default");

    let play = linterna::play::<Runs>(0).progress_saves(Some(saves.0.clone()));
    let mut driver = play.seed(9).launch_driver().unwrap();
    assert_eq!((driver.next_launch(0).0, driver.next_launch(0).0), (9, 9));
    assert_eq!(driver.next_launch(0).1.capabilities, Capabilities::none());
}

#[test]
fn without_saves_a_launch_game_keeps_nothing_and_other_games_get_no_driver() {
    let mut driver = linterna::play::<Runs>(0)
        .progress_saves(None)
        .launch_driver()
        .unwrap();
    assert!(driver.store().is_none());
    driver.save_profile(Some(json!(5)));
    assert_eq!(driver.next_launch(0).1.profile, Some(json!(5)));
    assert!(linterna::play::<Plain>(0).launch_driver().is_none());

    let session = linterna::play::<Runs>(4).seed(6).session().unwrap();
    let mut live = Live::from_session(session.clone(), None, 60).unwrap();
    let mut bare = session;
    assert_eq!(live.step(&action()), bare.step(&action()));
    assert_eq!(live.into_session().record(), bare.record());
}

#[test]
fn a_changed_config_file_is_polled_as_config_for_replacement() {
    let dir = Scratch::new("watch");
    let path = dir.0.join("runs.json");
    std::fs::write(&path, "1\n").unwrap();
    let common = Common {
        config: Some(path.clone()),
        ..Common::default()
    };
    let mut watch = ConfigWatch::new("0", common);
    assert!(watch.poll_config::<Runs>().is_none());
    std::thread::sleep(std::time::Duration::from_millis(20));
    std::fs::write(&path, "7\n").unwrap();
    let modified = std::fs::metadata(&path).unwrap().modified().unwrap();
    let later = modified + std::time::Duration::from_secs(2);
    std::fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(later)
        .unwrap();
    assert_eq!(watch.poll_config::<Runs>().unwrap().unwrap(), json!(7));
    assert!(watch.poll_config::<Runs>().is_none());
    std::fs::write(&path, "\"seven\"\n").unwrap();
    let file = std::fs::File::options().write(true).open(&path).unwrap();
    file.set_modified(later + std::time::Duration::from_secs(2))
        .unwrap();
    assert!(watch.poll_config::<Runs>().unwrap().is_err());

    let saves = Scratch::new("watch-saves");
    let play = || linterna::play::<Runs>(1).progress_saves(Some(saves.0.clone()));
    let mut live =
        Live::from_session(play().session().unwrap(), play().launch_driver(), 60).unwrap();
    live.step(&action());
    live.replace_config(json!(7)).unwrap();
    assert_eq!(
        *live.session().state(),
        (7, 1),
        "the new config with the latest profile"
    );
}
