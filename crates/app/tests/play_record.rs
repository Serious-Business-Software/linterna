use app::cli::{Subcommands, Tool};
use app::game_cmd::{Common, session_at, write_window_replay};
use clap::{Parser, error::ErrorKind};
use game::session::Session;
use physics::fixture::PhysicsFixture;
use runtime::config::SNAPSHOT_EVERY;
use std::time::{SystemTime, UNIX_EPOCH};

#[test]
fn live_play_accepts_a_recording_path() {
    let tool = Tool::try_parse_from(["linterna", "play", "pong", "--record", "run.json"])
        .expect("live play accepts a recording path");
    let Subcommands::Play(args) = tool.command else {
        panic!("expected live play");
    };
    assert_eq!(
        args.record.as_deref(),
        Some(std::path::Path::new("run.json"))
    );
}

#[test]
fn recording_requires_live_non_shell_play() {
    for extra in [&["--replay", "previous.json"][..], &["--shell"][..]] {
        let args = ["linterna", "play", "pong", "--record", "run.json"];
        let Err(error) = Tool::try_parse_from(args.into_iter().chain(extra.iter().copied())) else {
            panic!("recording should conflict with {extra:?}");
        };
        assert_eq!(error.kind(), ErrorKind::ArgumentConflict, "{error}");
    }
}

#[test]
fn recording_keeps_the_public_play_command_shape() {
    let command = app::game_cmd::GameCommand::Play {
        common: app::game_cmd::Common::default(),
        bindings: None,
        audio: None,
        mute: false,
        shell: false,
        save_slot: None,
        replay: None,
        speed: 1,
        exit_after_frames: None,
    };
    assert!(matches!(command, app::game_cmd::GameCommand::Play { .. }));
}

#[test]
fn custom_catalog_dispatch_validates_the_recording_option() {
    let tool = Tool::try_parse_from(["linterna", "play", "pong", "--record", "run.json"]).unwrap();
    let Subcommands::Play(mut args) = tool.command else {
        panic!("expected live play");
    };
    // A custom launcher can supply an invalid combination without going through Clap.
    args.shell = true;
    let err = app::Catalog::builtin().play(args).unwrap_err();
    assert!(err.to_string().contains("--record requires live play"));
}

#[test]
fn window_recording_writes_a_verifiable_replay_and_preserves_it_on_refusal() {
    let common = Common {
        seed: 17,
        ..Common::default()
    };
    let config = include_str!("../../physics/physics-fixture.json");
    let mut session = session_at::<PhysicsFixture>(config, &common, 3).unwrap();
    let resumed = Session::<PhysicsFixture>::resume(
        session.config_json().clone(),
        session.seed(),
        session.tick_index(),
        session.state().clone(),
        SNAPSHOT_EVERY,
    )
    .unwrap();

    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("linterna-record-{}-{nanos}", std::process::id()));
    let path = dir.join("run.json");
    let end_hash = session.seek(2).unwrap();
    let written = write_window_replay(&path, &session);
    let refused = write_window_replay(&path, &resumed);
    let file = std::fs::read_to_string(&path);
    if dir.exists() {
        std::fs::remove_dir_all(dir).unwrap();
    }
    written.unwrap();
    assert!(refused.is_err());
    let replay = game::replay::load_game_replay(&file.unwrap()).unwrap();
    assert_eq!(replay.inputs.len(), 2);
    assert_eq!(replay.hashes.last().unwrap(), &end_hash.to_hex());
    assert_eq!(replay.seed, 17);
    let differs = game::replay::verify::<PhysicsFixture>(&replay).unwrap();
    assert_eq!(differs, None);
}
