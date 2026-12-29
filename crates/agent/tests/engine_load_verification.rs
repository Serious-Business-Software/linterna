use agent::{Command, Engine, ErrorCode, NoProgress, Registry, Response, entry};
use game::Inputs;
use game::replay::{EventRecord, GameReplay};
use game::session::Session;
use std::path::PathBuf;

const CONFIG: &str = include_str!("../../pong/pong.json");

struct ReplayFile(PathBuf);

impl ReplayFile {
    fn write(name: &str, replay: &GameReplay) -> Self {
        let path = std::env::temp_dir().join(format!(
            "linterna-load-check-{}-{name}.json",
            std::process::id()
        ));
        std::fs::write(&path, serde_json::to_vec(replay).unwrap()).unwrap();
        Self(path)
    }

    fn load(&self, engine: &mut Engine, tick: Option<u32>) -> Result<Response, agent::AgentError> {
        engine.execute(
            Command::Load {
                path: self.0.clone(),
                tick,
            },
            &NoProgress,
        )
    }
}

impl Drop for ReplayFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn engine() -> Engine {
    Engine::new(Registry {
        entries: vec![entry::<pong::Pong>(CONFIG, "Pong")],
    })
}

fn replay() -> GameReplay {
    let mut session =
        Session::<pong::Pong>::from_json(serde_json::from_str(CONFIG).unwrap(), 7, 30).unwrap();
    for _ in 0..3 {
        session.step(&Inputs::default());
    }
    session.record()
}

#[test]
fn load_rejects_a_divergent_hash_without_opening_a_session() {
    let mut replay = replay();
    replay.hashes[1] = "0000000000000000".into();
    let file = ReplayFile::write("hash", &replay);
    let mut engine = engine();
    let err = file.load(&mut engine, Some(2)).unwrap_err();
    assert_eq!(err.code, ErrorCode::Replay);
    assert!(
        err.message.contains("tick 1") && err.message.contains("hash"),
        "{err}"
    );
    assert!(engine.session("s1").is_err());
    assert!(matches!(
        file.load(&mut engine, Some(1)).unwrap(),
        Response::Opened { session, tick: 1, hash } if session == "s1" && hash == replay.hashes[0]
    ));
}

#[test]
fn load_rejects_divergent_events_even_when_the_hash_matches() {
    let mut replay = replay();
    replay.events[0].push(EventRecord {
        kind: "extra-event".into(),
        id: 1,
        value: 1,
    });
    let file = ReplayFile::write("events", &replay);
    let err = file.load(&mut engine(), None).unwrap_err();
    assert_eq!(err.code, ErrorCode::Replay);
    assert!(
        err.message.contains("tick 0") && err.message.contains("events"),
        "{err}"
    );
}

#[test]
fn load_validates_shape_and_reads_hashes_only_through_the_requested_tick() {
    let mut replay = replay();
    replay.hashes[2] = "not-a-hash".into();
    let file = ReplayFile::write("syntax", &replay);
    let mut engine = engine();
    let err = file.load(&mut engine, None).unwrap_err();
    assert_eq!(err.code, ErrorCode::Replay);
    assert!(err.message.contains("hashes[2]"), "{err}");
    assert!(engine.session("s1").is_err());
    assert!(matches!(
        file.load(&mut engine, Some(2)).unwrap(),
        Response::Opened { tick: 2, .. }
    ));
    replay.events.pop();
    let file = ReplayFile::write("length", &replay);
    let err = file.load(&mut engine, Some(1)).unwrap_err();
    assert_eq!(err.code, ErrorCode::Replay);
    assert!(err.message.contains("different lengths"), "{err}");
}

#[test]
fn agent_replay_operations_refuse_unavailable_content_even_at_tick_zero() {
    let mut replay = replay();
    replay.version = game::replay::GAME_REPLAY_CONTENT_VERSION;
    replay.content = Some(game::content::ContentManifest {
        packs: vec![game::content::ContentRef {
            id: "required-pack".into(),
            version: "1.0.0".into(),
            hash: "00".repeat(32),
        }],
        mods_runtime: None,
    });
    let Err(expected) = Session::<pong::Pong>::from_replay(&replay, 30) else {
        panic!("loading without packs should be refused");
    };
    let expected = expected.to_string();
    let file = ReplayFile::write("content", &replay);
    let mut engine = engine();
    let err = file.load(&mut engine, Some(0)).unwrap_err();
    assert_eq!(err.code, ErrorCode::Replay);
    assert_eq!(err.message, expected);
    assert!(engine.session("s1").is_err());
    let err = engine
        .execute(
            Command::Verify {
                path: file.0.clone(),
            },
            &NoProgress,
        )
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::Replay);
    assert_eq!(err.message, expected);
}
