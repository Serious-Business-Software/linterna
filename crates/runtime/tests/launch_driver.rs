//! The launch driver (E4 rules 6 to 8 and 13): what it loads, sets aside, saves and hands the next session.

use game::launch::{Capabilities, LocalDate, Microphone};
use game::{ConfigError, DrawList, Fx, Game, Inputs, StateHasher, TickCtx, View, WorldPos};
use runtime::launch::{LaunchDriver, MAX_PROFILE_BYTES, MemoryProfile, ScriptedClock, SeedPolicy};
use serde_json::{Value, json};

/// A game whose profile must be an object; version 1 profiles (`{"n": x}`) are migrated to `{"v": 2, "n": x}`.
struct Records;

impl Game for Records {
    type Config = u32;
    type State = u32;
    const NAME: &'static str = "records";
    const TICK_RATE: u32 = 60;
    const LAUNCH_CONTEXT: bool = true;

    fn init(_: &u32, _: u32) -> Result<u32, ConfigError> {
        Ok(0)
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

    fn read_profile(saved: Value) -> Result<Value, String> {
        match saved {
            Value::Object(mut map) => {
                map.entry("v").or_insert(json!(2));
                Ok(Value::Object(map))
            }
            other => Err(format!("{other} is not a profile")),
        }
    }
}

type Driver = LaunchDriver<MemoryProfile, ScriptedClock>;

fn clock() -> ScriptedClock {
    ScriptedClock {
        today: LocalDate::new(2026, 12, 12),
        wall: 1_000,
        next_entropy: 40,
    }
}

fn driver_over(store: MemoryProfile, seeds: SeedPolicy) -> (Driver, Option<String>) {
    let caps = Capabilities {
        motion: true,
        ..Capabilities::none()
    };
    Driver::live::<Records>(Some(store), clock(), caps, seeds)
}

fn saved(text: &[u8]) -> MemoryProfile {
    MemoryProfile {
        text: Some(text.to_vec()),
        ..MemoryProfile::default()
    }
}

fn stored(driver: &Driver) -> Option<Vec<u8>> {
    driver.store().unwrap().text.clone()
}

#[test]
fn a_new_player_gets_no_profile_and_then_their_latest_one() {
    let (mut driver, warning) = driver_over(MemoryProfile::default(), SeedPolicy::Fixed(5));
    assert_eq!(warning, None);
    let (seed, context) = driver.next_launch(3);
    assert_eq!((seed, context.entry, context.profile), (5, 3, None));
    assert_eq!(context.date, LocalDate::new(2026, 12, 12));
    assert!(context.capabilities.motion);
    assert_eq!(context.capabilities.microphone, Microphone::Absent);
    driver.save_profile(Some(json!({"v": 2, "n": 1})));
    assert_eq!(stored(&driver), Some(br#"{"n":1,"v":2}"#.to_vec()));
    let (seed, context) = driver.next_launch(0);
    assert_eq!((seed, context.profile), (5, Some(json!({"v": 2, "n": 1}))));
    assert_eq!(driver.store().unwrap().writes, 1);
}

#[test]
fn saved_profiles_are_migrated_before_the_session_sees_them() {
    let (mut driver, warning) = driver_over(saved(br#"{"n":7}"#), SeedPolicy::Entropy);
    assert_eq!(warning, None);
    let (seed, context) = driver.next_launch(0);
    assert_eq!(context.profile, Some(json!({"n": 7, "v": 2})));
    assert_eq!(seed, 40);
    assert_eq!(driver.next_launch(0).0, 41);
    assert_eq!(driver.store().unwrap().writes, 0);
}

#[test]
fn unreadable_saves_are_set_aside_and_saving_goes_on() {
    for (bytes, reason) in [
        (&b"{not json"[..], "key must be a string"),
        (&b"[1, 2]"[..], "is not a profile"),
        (&[0xff, 0xfe][..], "not text"),
    ] {
        let (mut driver, warning) = driver_over(saved(bytes), SeedPolicy::Fixed(1));
        let warning = warning.unwrap();
        assert!(
            warning.contains(reason) && warning.contains("set aside"),
            "{warning}"
        );
        assert_eq!(driver.store().unwrap().aside, vec![bytes.to_vec()]);
        assert_eq!(driver.next_launch(0).1.profile, None);
        driver.save_profile(Some(json!({"n": 1})));
        assert_eq!(stored(&driver), Some(br#"{"n":1}"#.to_vec()));
    }
}

#[test]
fn a_null_save_is_no_profile() {
    let (mut driver, warning) = driver_over(saved(b"null"), SeedPolicy::Fixed(1));
    assert_eq!((warning, driver.next_launch(0).1.profile), (None, None));
    driver.save_profile(Some(Value::Null));
    driver.save_profile(None);
    assert_eq!(driver.store().unwrap().writes, 0);
    assert_eq!(driver.next_launch(0).1.profile, None);
}

#[test]
fn a_failed_set_aside_turns_saving_off_but_the_next_session_still_gets_the_latest_profile() {
    let store = MemoryProfile {
        fail_aside: true,
        ..saved(b"{broken")
    };
    let (mut driver, warning) = driver_over(store, SeedPolicy::Fixed(1));
    assert!(warning.unwrap().contains("not set aside"));
    driver.save_profile(Some(json!({"n": 2})));
    assert_eq!(stored(&driver), Some(b"{broken".to_vec()));
    assert_eq!(driver.store().unwrap().writes, 0);
    assert_eq!(driver.next_launch(0).1.profile, Some(json!({"n": 2})));
}

#[test]
fn a_load_outage_never_writes_and_retries_until_the_game_saves() {
    let store = MemoryProfile {
        fail_load: true,
        ..saved(br#"{"n":9}"#)
    };
    let (mut driver, warning) = driver_over(store.clone(), SeedPolicy::Fixed(1));
    assert!(warning.unwrap().contains("not loaded"));
    assert_eq!(driver.next_launch(0).1.profile, None);
    driver.store_mut().unwrap().fail_load = false;
    assert_eq!(
        driver.next_launch(0).1.profile,
        Some(json!({"n": 9, "v": 2}))
    );
    driver.save_profile(Some(json!({"n": 10})));
    assert_eq!(stored(&driver), Some(br#"{"n":10}"#.to_vec()));

    let (mut driver, _) = driver_over(store, SeedPolicy::Fixed(1));
    driver.save_profile(Some(json!({"n": 1})));
    assert!(
        driver
            .take_warnings()
            .iter()
            .any(|w| w.contains("not saving this visit"))
    );
    driver.store_mut().unwrap().fail_load = false;
    assert_eq!(driver.next_launch(0).1.profile, Some(json!({"n": 1})));
    driver.save_profile(Some(json!({"n": 2})));
    assert_eq!(stored(&driver), Some(br#"{"n":9}"#.to_vec()));
    assert_eq!(driver.store().unwrap().writes, 0);
}

#[test]
fn a_failed_write_is_retried_at_the_next_session_start() {
    let store = MemoryProfile {
        fail_save: true,
        ..MemoryProfile::default()
    };
    let (mut driver, _) = driver_over(store, SeedPolicy::Fixed(1));
    driver.save_profile(Some(json!({"n": 3})));
    assert!(
        driver
            .take_warnings()
            .iter()
            .any(|w| w.contains("not saved"))
    );
    assert_eq!(stored(&driver), None);
    driver.store_mut().unwrap().fail_save = false;
    let (_, context) = driver.next_launch(0);
    assert_eq!(context.profile, Some(json!({"n": 3})));
    assert_eq!(stored(&driver), Some(br#"{"n":3}"#.to_vec()));
    driver.next_launch(0);
    assert_eq!(driver.store().unwrap().writes, 1);
}

#[test]
fn an_oversized_profile_is_not_written_but_reaches_the_next_session() {
    let (mut driver, _) = driver_over(MemoryProfile::default(), SeedPolicy::Fixed(1));
    let big = json!({"pad": "x".repeat(MAX_PROFILE_BYTES)});
    driver.save_profile(Some(big.clone()));
    assert!(
        driver
            .take_warnings()
            .iter()
            .any(|w| w.contains("over the limit"))
    );
    assert_eq!(driver.store().unwrap().writes, 0);
    assert_eq!(driver.next_launch(0).1.profile, Some(big));
    assert_eq!(driver.store().unwrap().writes, 0);
}

#[test]
fn a_host_without_a_store_warns_once_and_saves_nothing() {
    let (mut driver, warning) =
        Driver::live::<Records>(None, clock(), Capabilities::none(), SeedPolicy::Fixed(1));
    assert!(warning.unwrap().contains("not be saved"));
    driver.save_profile(Some(json!({"n": 1})));
    assert!(driver.take_warnings().is_empty());
    assert_eq!(driver.next_launch(0).1.profile, Some(json!({"n": 1})));
    assert!(driver.store().is_none());
}
