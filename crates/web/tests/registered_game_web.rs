//! A game from another repository registers itself with the browser player, and every entry point that takes a game
//! name then serves it as it serves a built-in game: restart overrides, the checkpoint tick, replay and save
//! verification and their hashes, its sounds, and the list of games in errors. Pong, registered under other names,
//! stands in for such a game.

use web::GameEntry;

const PONG: &str = include_str!("../../pong/pong.json");
const REPLAY: &str = include_str!("../../../fixtures/input-contract/pong-replay.json");
const SAVE: &str = include_str!("../../../fixtures/input-contract/pong-shell.json");

fn pong_sounds(
    backend: Box<dyn audio::AudioBackend>,
) -> anyhow::Result<audio::AudioPlayer<Box<dyn audio::AudioBackend>>> {
    pong::sounds::audio_player(backend)
}

#[test]
fn a_registered_game_restarts_only_with_valid_overrides() {
    web::register(GameEntry::new::<pong::Pong>(
        "pong-registered-restart",
        PONG,
    ));
    let good = vec!["/p1=\"bot\"".to_string()];
    assert_eq!(
        web::restart_overrides("pong-registered-restart", &good),
        web::restart_overrides("pong", &good)
    );
    assert_eq!(
        web::restart_overrides("pong-registered-restart", &good),
        Ok(())
    );
    let bad = vec!["/nope=1".to_string()];
    let error = web::restart_overrides("pong-registered-restart", &bad).unwrap_err();
    assert_eq!(Err(error), web::restart_overrides("pong", &bad));
}

#[test]
fn a_registered_game_has_its_checkpoint_tick() {
    web::register(GameEntry::new::<pong::Pong>(
        "pong-registered-default",
        PONG,
    ));
    web::register(GameEntry::new::<pong::Pong>("pong-registered-early", PONG).checkpoint(600));
    assert_eq!(
        web::checkpoint_tick("pong-registered-default"),
        web::CHECKPOINT_TICK
    );
    assert_eq!(web::checkpoint_tick("pong-registered-early"), 600);
}

#[test]
fn a_registered_game_verifies_replays_and_saves_like_the_built_in_one() {
    web::register(GameEntry::new::<pong::Pong>("pong-registered-verify", PONG));
    let replay = web::verify_game_replay("pong-registered-verify", REPLAY).unwrap();
    assert_eq!(replay, web::verify_game_replay("pong", REPLAY).unwrap());
    assert_eq!(
        web::game_replay_hash("pong-registered-verify", REPLAY),
        replay
    );
    assert!(web::game_replay_hash("pong-registered-verify", "{").starts_with("error:"));
    let save = web::verify_game_save("pong-registered-verify", SAVE).unwrap();
    assert_eq!(save, web::verify_game_save("pong", SAVE).unwrap());
    assert_eq!(web::game_save_hash("pong-registered-verify", SAVE), save);
    assert!(web::game_save_hash("pong-registered-verify", "{").starts_with("error:"));
}

#[test]
fn a_registered_game_plays_its_sounds() {
    web::register(GameEntry::new::<pong::Pong>("pong-registered-quiet", PONG));
    web::register(
        GameEntry::new::<pong::Pong>("pong-registered-loud", PONG)
            .sounds(pong_sounds)
            .bindings("{}")
            .unattended(),
    );
    let quiet = Box::new(audio::NullBackend::recording());
    assert!(web::registered_audio_player("pong-registered-quiet", quiet).is_none());
    let loud = Box::new(audio::NullBackend::recording());
    let player = web::registered_audio_player("pong-registered-loud", loud)
        .expect("it has sounds")
        .expect("they decode");
    let built_in = web::game_audio_player("pong", audio::NullBackend::recording())
        .unwrap()
        .unwrap();
    for bus in [audio::Bus::Music, audio::Bus::Sfx] {
        assert_eq!(player.volume(bus), built_in.volume(bus));
    }
    let unknown = Box::new(audio::NullBackend::recording());
    assert!(web::registered_audio_player("pong-never-registered", unknown).is_none());
}

#[test]
fn registering_again_replaces_and_unknown_games_list_the_registered_ones() {
    web::register(GameEntry::new::<pong::Pong>("pong-registered-twice", PONG));
    web::register(GameEntry::new::<pong::Pong>("pong-registered-twice", PONG).checkpoint(5));
    assert_eq!(web::checkpoint_tick("pong-registered-twice"), 5);
    let names = web::game_names();
    assert_eq!(
        names
            .iter()
            .filter(|n| **n == "pong-registered-twice")
            .count(),
        1
    );
    assert!(names.contains(&"pong"), "{names:?}");
    let error = web::verify_game_replay("pong-never-registered", REPLAY).unwrap_err();
    assert!(error.contains("pong-registered-twice"), "{error}");
    assert!(error.contains("pong-never-registered"), "{error}");
}

#[test]
fn an_entry_says_how_it_runs() {
    let plain = GameEntry::new::<pong::Pong>("pong-registered-plain", PONG);
    assert_eq!(plain.name(), "pong-registered-plain");
    assert_eq!(plain.config(), PONG);
    assert!(
        plain.own_bindings().is_none() && !plain.uses_shell_bindings() && !plain.is_unattended()
    );
    let shelled = GameEntry::shell::<pong::Pong>("pong-registered-shell", PONG)
        .bindings("{}")
        .unattended();
    assert!(shelled.uses_shell_bindings() && shelled.is_unattended());
    assert_eq!(shelled.own_bindings(), Some("{}"));
    web::register(shelled);
    let save = web::verify_game_save("pong-registered-shell", SAVE).unwrap();
    assert_eq!(save, web::verify_game_save("pong", SAVE).unwrap());
}
