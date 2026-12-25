//! OT-3: a config file whose completed config equals the live one restarts nothing (on-demand tools contract, rule
//! 12), so writing the live values back to the file leaves the game running.

use game::Inputs;
use pong::Pong;
use runtime::config::{Common, ConfigWatch, same_config};
use runtime::launch::{LiveSession, MemoryProfile, ScriptedClock};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

const DEFAULT: &str = include_str!("../../pong/pong.json");

fn write(path: &Path, text: &str, age: u64) {
    std::fs::write(path, text).unwrap();
    let file = std::fs::File::options().write(true).open(path).unwrap();
    file.set_modified(SystemTime::now() - Duration::from_secs(age))
        .unwrap();
}

fn file(test: &str) -> PathBuf {
    let name = format!("linterna-watch-equal-{test}-{}.json", std::process::id());
    std::env::temp_dir().join(name)
}

#[test]
fn a_file_that_says_what_is_live_is_no_change() {
    let path = file("live");
    write(&path, DEFAULT, 100);
    let common = Common {
        config: Some(path.clone()),
        ..Common::default()
    };
    let mut watch = ConfigWatch::new(DEFAULT, common);
    let config: Value = serde_json::from_str(DEFAULT).unwrap();
    let mut live =
        LiveSession::<Pong, MemoryProfile, ScriptedClock>::live(config.clone(), 1, None, 60)
            .unwrap();
    live.step(&Inputs::default());
    assert!(watch.poll_new_config::<Pong>(live.config()).is_none());

    write(&path, &config.to_string(), 90);
    assert!(
        watch.poll_new_config::<Pong>(live.config()).is_none(),
        "the same values, written another way"
    );

    write(
        &path,
        &DEFAULT.replace("\"win_score\": 7", "\"win_score\": 3"),
        80,
    );
    let changed = watch.poll_new_config::<Pong>(live.config());
    live.replace_config(changed.unwrap().unwrap()).unwrap();
    assert_eq!(live.config()["win_score"], json!(3));

    write(&path, "{ not json", 70);
    let broken = watch.poll_new_config::<Pong>(live.config());
    assert!(broken.unwrap().is_err());
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn configs_compare_completed() {
    let config: Value = serde_json::from_str(DEFAULT).unwrap();
    let mut other = config.clone();
    assert!(same_config::<Pong>(&config, &other));
    assert!(same_config::<Pong>(&config, &json!({})), "a missing key");
    other["win_score"] = json!(8);
    assert!(!same_config::<Pong>(&config, &other));
    assert!(!same_config::<Pong>(&json!(null), &json!(null)));
}
