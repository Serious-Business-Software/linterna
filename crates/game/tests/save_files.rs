mod keeper;

use game::save::{SAVE_FORMAT_VERSION, SaveError, SaveFile};
use game::session::Session;
use keeper::{Keeper, KeeperConfig, KeeperNext, KeeperV1, Leaky, input_at};

fn played<G: game::Game<Config = KeeperConfig>>(ticks: u32) -> Session<G> {
    let mut s = Session::<G>::new(KeeperConfig { step: 1 }, 5, 16).unwrap();
    for t in 0..ticks {
        s.step(&input_at(t));
    }
    s
}

#[test]
fn a_loaded_save_plays_on_like_the_uninterrupted_run() {
    let mut full = played::<Keeper>(0);
    let hashes: Vec<_> = (0..400).map(|t| full.step(&input_at(t))).collect();
    for n in [0, 1, 37, 250] {
        let text = SaveFile::of(&played::<Keeper>(n), 1_000).unwrap().to_json();
        let mut loaded: Session<Keeper> = SaveFile::from_json(&text)
            .unwrap()
            .into_session(16)
            .unwrap();
        assert_eq!(loaded.tick_index(), n);
        if n > 0 {
            assert_eq!(loaded.hash(), hashes[n as usize - 1]);
        }
        for t in n..400 {
            assert_eq!(
                loaded.step(&input_at(t)),
                hashes[t as usize],
                "saved at {n}, tick {t}"
            );
        }
    }
}

#[test]
fn a_save_records_its_details() {
    let session = played::<Keeper>(90);
    let file = SaveFile::of(&session, 1_797_000_000_123).unwrap();
    assert_eq!(file.format, "linterna-save");
    assert_eq!(file.format_version, SAVE_FORMAT_VERSION);
    assert_eq!(
        (file.game.as_str(), file.game_version.as_str()),
        ("keeper", "2.0.0")
    );
    assert_eq!((file.state_version, file.tick, file.seed), (2, 90, 5));
    assert_eq!(file.config, serde_json::json!({ "step": 1 }));
    assert_eq!(file.hash, session.hash().to_hex());
    assert_eq!(file.label, format!("{} coins", session.state().coins));
    let info = file.info("quick");
    assert_eq!(
        (info.slot.as_str(), info.tick, info.saved_at_ms),
        ("quick", 90, 1_797_000_000_123)
    );
    assert_eq!(info.label, file.label);
    assert_eq!(SaveFile::from_json(&file.to_json()).unwrap(), file);
}

#[test]
fn damaged_text_is_corrupt() {
    let text = SaveFile::of(&played::<Keeper>(20), 0).unwrap().to_json();
    for bad in [&text[..text.len() / 2], "", "{", "\u{0}"] {
        assert!(
            matches!(SaveFile::from_json(bad), Err(SaveError::Corrupt(_))),
            "{bad:?}"
        );
    }
    let no_state = text.replacen("\"state\":", "\"stat\":", 1);
    assert!(matches!(
        SaveFile::from_json(&no_state),
        Err(SaveError::Corrupt(_))
    ));
}

#[test]
fn other_json_is_not_a_save() {
    for other in [
        "[]",
        "{}",
        "{\"format\":\"something-else\",\"format_version\":1}",
        "7",
    ] {
        assert_eq!(
            SaveFile::from_json(other),
            Err(SaveError::NotASave),
            "{other}"
        );
    }
}

#[test]
fn a_newer_envelope_is_named_not_called_damaged() {
    // Format 3 is a save with content packs (mods and runtime content, rule 16), so the newest readable is one more.
    let newer = format!(
        "{{\"format\":\"linterna-save\",\"format_version\":{},\"whatever\":true}}",
        SAVE_FORMAT_VERSION + 2
    );
    assert_eq!(
        SaveFile::from_json(&newer),
        Err(SaveError::NewerFormat {
            found: SAVE_FORMAT_VERSION + 2,
            supported: SAVE_FORMAT_VERSION + 1
        })
    );
}

#[test]
fn any_changed_byte_fails_the_checksum() {
    let file = SaveFile::of(&played::<Keeper>(60), 0).unwrap();
    let text = file.to_json();
    let tick = text.replacen("\"tick\":60", "\"tick\":61", 1);
    let seed = text.replacen("\"seed\":5", "\"seed\":6", 1);
    let label = text.replacen("coins\"", "coinz\"", 1);
    for bad in [tick, seed, label] {
        assert_ne!(bad, text);
        assert_eq!(
            SaveFile::from_json(&bad),
            Err(SaveError::Corrupt("the checksum does not match".into()))
        );
    }
    let at = text.rfind(",\"checksum\":").unwrap();
    let unsealed = format!("{}}}", &text[..at]);
    assert_eq!(
        SaveFile::from_json(&unsealed),
        Err(SaveError::Corrupt("the checksum is missing".into()))
    );
    assert_eq!(SaveFile::from_json(&format!("{text}\n")), Ok(file));
}

#[test]
fn a_field_added_in_a_later_release_loads_without_a_migration() {
    let old = SaveFile::of(&played::<Keeper>(80), 0).unwrap();
    let mut loaded = old.into_session::<KeeperNext>(16).unwrap();
    assert_eq!(loaded.state().bonus, 0);
    let mut full = played::<KeeperNext>(80);
    assert_eq!(loaded.hash(), full.hash());
    for t in 80..200 {
        assert_eq!(
            loaded.step(&input_at(t)),
            full.step(&input_at(t)),
            "tick {t}"
        );
    }
}

#[test]
fn an_older_state_version_is_migrated_and_plays_on() {
    let mut v1 = played::<KeeperV1>(0);
    let hashes: Vec<_> = (0..300).map(|t| v1.step(&input_at(t))).collect();
    let old = SaveFile::of(&played::<KeeperV1>(120), 0).unwrap();
    assert_eq!(old.state_version, 1);
    let mut loaded = SaveFile::from_json(&old.to_json())
        .unwrap()
        .into_session::<Keeper>(16)
        .unwrap();
    assert_eq!(loaded.tick_index(), 120);
    assert_eq!(loaded.hash(), hashes[119]);
    for t in 120..300 {
        assert_eq!(loaded.step(&input_at(t)), hashes[t as usize], "tick {t}");
    }
}

#[test]
fn a_newer_state_version_is_refused() {
    let newer = SaveFile::of(&played::<Keeper>(5), 0).unwrap();
    assert_eq!(
        newer.into_session::<KeeperV1>(16).err(),
        Some(SaveError::NewerState {
            found: 2,
            current: 1
        })
    );
}

#[test]
fn a_failed_migration_names_the_version() {
    let mut old = SaveFile::of(&played::<KeeperV1>(5), 0).unwrap();
    old.state = serde_json::json!({ "pos": old.state["pos"].clone() });
    assert_eq!(
        old.into_session::<Keeper>(16).err(),
        Some(SaveError::Migration {
            from: 1,
            message: "no count".into()
        })
    );
    let mut ancient = SaveFile::of(&played::<KeeperV1>(5), 0).unwrap();
    ancient.state_version = 0;
    assert!(matches!(
        ancient.into_session::<Keeper>(16),
        Err(SaveError::Migration { from: 0, .. })
    ));
}

#[test]
fn another_games_save_is_refused() {
    let file = SaveFile::of(&played::<Leaky>(0), 0).unwrap();
    assert_eq!(
        file.into_session::<Keeper>(16).err(),
        Some(SaveError::WrongGame {
            expected: "keeper".into(),
            found: "leaky".into()
        })
    );
}

#[test]
fn a_saved_config_the_game_rejects_is_a_config_error() {
    let mut file = SaveFile::of(&played::<Keeper>(5), 0).unwrap();
    file.config = serde_json::json!({ "step": 0 });
    assert!(matches!(
        file.into_session::<Keeper>(16),
        Err(SaveError::Config(_))
    ));
}

#[test]
fn a_state_that_would_not_load_back_is_refused_when_saving() {
    let err = SaveFile::of(&played::<Leaky>(3), 0).err().unwrap();
    assert!(matches!(err, SaveError::Unsaveable(_)), "{err:?}");
}

#[test]
fn a_state_that_does_not_parse_is_corrupt() {
    let mut file = SaveFile::of(&played::<Keeper>(10), 0).unwrap();
    file.state = serde_json::json!({ "coins": "many" });
    let file = SaveFile::from_json(&file.to_json()).unwrap();
    assert!(matches!(
        file.into_session::<Keeper>(16),
        Err(SaveError::Corrupt(_))
    ));
}

#[test]
fn a_save_rewritten_whole_by_a_tool_is_trusted() {
    let mut file = SaveFile::of(&played::<Keeper>(60), 0).unwrap();
    file.state["coins"] = serde_json::json!(1_000_000);
    let file = SaveFile::from_json(&file.to_json()).unwrap();
    assert_eq!(
        file.into_session::<Keeper>(16).unwrap().state().coins,
        1_000_000
    );
}
