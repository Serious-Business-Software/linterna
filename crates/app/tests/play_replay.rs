//! `play <game> --replay <file>` starts from the replay's config and seed and plays its inputs back (F-87).

use app::game_cmd::{Common, GameCommand, replay_playback};
use app::registry;
use samples::dodge::Dodge;
use samples::platformer::Platformer;

fn recorded_dodge(tag: &str) -> String {
    let path = std::env::temp_dir().join(format!(
        "linterna-play-replay-{tag}-{}.json",
        std::process::id()
    ));
    let common = Common {
        seed: 9,
        ..Common::default()
    };
    registry::run_command(
        "dodge",
        GameCommand::Run {
            common,
            ticks: 90,
            record: Some(path.clone()),
        },
    )
    .unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    text
}

#[test]
fn playing_the_inputs_back_reaches_the_recorded_hash() {
    let text = recorded_dodge("hash");
    let replay = game::replay::load_game_replay(&text).unwrap();
    let (mut session, inputs) = replay_playback::<Dodge>(&text, 3).unwrap();
    assert_eq!(inputs.speed, 3);
    assert_eq!(inputs.inputs.len(), 90);
    let mut tick = 0;
    while let Some(input) = inputs.at(tick) {
        session.step(&input);
        tick += 1;
    }
    assert_eq!(session.tick_index(), 90);
    assert_eq!(&session.hash().to_hex(), replay.hashes.last().unwrap());
}

#[test]
fn a_replay_of_another_game_is_refused() {
    let text = recorded_dodge("other");
    let error = replay_playback::<Platformer>(&text, 1)
        .err()
        .unwrap()
        .to_string();
    assert!(error.contains("dodge"), "{error}");
}
