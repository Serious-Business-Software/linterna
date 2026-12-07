//! Editing a game's config file while it plays reloads it into a fresh session; a broken edit keeps the old
//! one (F-88).

use pong::Pong;
use runtime::config::{Common, ConfigWatch, session_at};
use std::time::{Duration, SystemTime};

const DEFAULT: &str = include_str!("../../pong/pong.json");

fn write(path: &std::path::Path, text: &str, age: u64) {
    std::fs::write(path, text).unwrap();
    let when = SystemTime::now() - Duration::from_secs(age);
    std::fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(when)
        .unwrap();
}

#[test]
fn a_changed_file_reloads_and_a_broken_one_is_reported() {
    let path =
        std::env::temp_dir().join(format!("linterna-config-watch-{}.json", std::process::id()));
    write(&path, DEFAULT, 100);
    let common = Common {
        config: Some(path.clone()),
        ..Common::default()
    };
    let mut watch = ConfigWatch::new(DEFAULT, common.clone());
    assert!(watch.poll::<Pong>().is_none(), "unchanged");

    let faster = DEFAULT.replace("\"win_score\": 7", "\"win_score\": 3");
    assert_ne!(faster, DEFAULT);
    write(&path, &faster, 50);
    let reloaded = watch.poll::<Pong>().unwrap().unwrap();
    let expected = session_at::<Pong>(DEFAULT, &common, 0).unwrap();
    assert_eq!(reloaded.hash(), expected.hash());
    assert_eq!(reloaded.tick_index(), 0);
    assert!(watch.poll::<Pong>().is_none(), "seen already");

    write(&path, "{ not json", 10);
    assert!(watch.poll::<Pong>().unwrap().is_err());
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn without_a_config_file_nothing_reloads() {
    let mut watch = ConfigWatch::new(DEFAULT, Common::default());
    assert!(watch.poll::<Pong>().is_none());
}
