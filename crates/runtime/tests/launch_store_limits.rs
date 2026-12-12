//! Review fixes to the profile store and driver: the set-aside name search is bounded, and a failed write's warning
//! says why.

use game::launch::{Capabilities, LaunchContext};
use game::{ConfigError, DrawList, Fx, Game, Inputs, StateHasher, TickCtx, View, WorldPos};
use runtime::launch::{
    LaunchDriver, MAX_ASIDES, MemoryProfile, ProfileStore, ScriptedClock, SeedPolicy, SlotProfile,
};
use runtime::saves::SaveSlots;
use std::path::PathBuf;

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let dir = std::env::temp_dir().join(format!(
            "linterna-store-limits-{name}-{}",
            std::process::id()
        ));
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

#[test]
fn set_asides_stop_at_the_limit() {
    let dir = Scratch::new("limit");
    let mut store = SlotProfile::new(SaveSlots::in_dir(dir.0.clone()), "kat");
    for n in 1..=MAX_ASIDES {
        let name = match n {
            1 => "linterna-profile-kat-unreadable.json".to_string(),
            n => format!("linterna-profile-kat-unreadable-{n}.json"),
        };
        std::fs::write(dir.0.join(name), "old").unwrap();
    }
    store.save("{broken").unwrap();
    let err = store.set_aside().unwrap_err();
    assert!(err.contains(&MAX_ASIDES.to_string()), "{err}");
    assert_eq!(
        store.load(),
        Ok(Some(Ok("{broken".to_string()))),
        "the save stays where it is"
    );
}

struct Plain;

impl Game for Plain {
    type Config = u32;
    type State = u32;
    const NAME: &'static str = "plain-launch";
    const TICK_RATE: u32 = 60;
    const LAUNCH_CONTEXT: bool = true;

    fn init(config: &u32, seed: u32) -> Result<u32, ConfigError> {
        Plain::init_launched(config, seed, &LaunchContext::default())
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

#[test]
fn a_failed_write_says_why() {
    let store = MemoryProfile {
        fail_save: true,
        ..MemoryProfile::default()
    };
    let (mut driver, _) = LaunchDriver::live::<Plain>(
        Some(store),
        ScriptedClock::default(),
        Capabilities::none(),
        SeedPolicy::Fixed(1),
    );
    driver.save_profile(Some(serde_json::json!({"n": 1})));
    let warnings = driver.take_warnings().join("; ");
    assert!(warnings.contains("storage full"), "{warnings}");
}
