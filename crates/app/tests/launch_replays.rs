//! Replays of launched sessions (E4 rule 2) replay as they ran: the agent's `load` and `verify`, `app play
//! --replay` and clips start from the replay's launch context, and refuse a version that does not match it.

use agent::{Command, Engine, NoProgress, Registry, Response, entry};
use app::game_cmd::replay_playback;
use game::launch::{Capabilities, LaunchContext, LocalDate};
use game::replay::GameReplay;
use game::session::Session;
use game::{
    ConfigError, DrawList, Fx, Game, Inputs, StateHasher, TickCtx, View, WorldPos, buttons,
};
use serde_json::json;
use std::path::PathBuf;

/// A game whose every tick depends on its context: the date, the entry and the saved count.
struct Dated;

impl Game for Dated {
    type Config = u32;
    type State = (u32, u32, u64);
    const NAME: &'static str = "dated";
    const TICK_RATE: u32 = 60;
    const LAUNCH_CONTEXT: bool = true;

    fn init(config: &u32, seed: u32) -> Result<(u32, u32, u64), ConfigError> {
        Dated::init_launched(config, seed, &LaunchContext::default())
    }

    fn init_launched(_: &u32, _: u32, l: &LaunchContext) -> Result<(u32, u32, u64), ConfigError> {
        let day = l.date.map_or(0, LocalDate::yyyymmdd);
        let saved = l.profile.as_ref().and_then(|p| p.as_u64()).unwrap_or(0);
        Ok((day, l.entry, saved))
    }

    fn tick(state: &mut (u32, u32, u64), inputs: &Inputs, ctx: &mut TickCtx) {
        state.0 = state.0.wrapping_add(state.1 + 1);
        if inputs.players[0].buttons & buttons::ACTION != 0 {
            state.2 += 1;
            ctx.save_profile();
        }
    }

    fn hash(state: &(u32, u32, u64), h: &mut StateHasher) {
        h.write_u32(state.0);
        h.write_u32(state.1);
        h.write_u32(state.2 as u32);
    }

    fn draw(_: &(u32, u32, u64), _: &mut DrawList) {}

    fn view(_: &(u32, u32, u64)) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::ONE,
        }
    }
}

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Scratch {
        let file = format!("linterna-launch-replay-{}-{name}.json", std::process::id());
        Scratch(std::env::temp_dir().join(file))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn launched_replay() -> GameReplay {
    let context = LaunchContext {
        date: LocalDate::new(2026, 12, 12),
        capabilities: Capabilities::none(),
        entry: 3,
        profile: Some(json!(5)),
        saves: Vec::new(),
    };
    let mut session = Session::<Dated>::launched(0, 9, context, 60).unwrap();
    for t in 0..40u16 {
        let mut inputs = Inputs::default();
        inputs.players[0].buttons = if t % 7 == 0 { buttons::ACTION } else { 0 };
        session.step(&inputs);
    }
    let replay = session.record();
    assert_eq!(replay.version, 2);
    replay
}

fn written(name: &str, replay: &GameReplay) -> Scratch {
    let file = Scratch::new(name);
    std::fs::write(&file.0, serde_json::to_string(replay).unwrap()).unwrap();
    file
}

fn engine() -> Engine {
    Engine::new(Registry {
        entries: vec![entry::<Dated>("0", "A dated test game")],
    })
}

#[test]
fn the_agent_loads_and_verifies_a_launched_replay() {
    let replay = launched_replay();
    let file = written("agent", &replay);
    let mut e = engine();
    let verified = e
        .execute(
            Command::Verify {
                path: file.0.clone(),
            },
            &NoProgress,
        )
        .unwrap();
    assert!(
        matches!(verified, Response::Verified { ok: true, .. }),
        "{verified:?}"
    );
    let load = Command::Load {
        path: file.0.clone(),
        tick: None,
    };
    let Response::Opened { hash, tick, .. } = e.execute(load, &NoProgress).unwrap() else {
        panic!("expected Opened");
    };
    assert_eq!((tick, &hash), (40, replay.hashes.last().unwrap()));
}

#[test]
fn versions_that_do_not_match_the_context_are_refused() {
    let mut replay = launched_replay();
    replay.version = 1;
    let file = written("v1-with-launch", &replay);
    let mut e = engine();
    let err = e
        .execute(
            Command::Verify {
                path: file.0.clone(),
            },
            &NoProgress,
        )
        .unwrap_err();
    assert!(err.message.contains("version 1"), "{err}");
    let load = Command::Load {
        path: file.0.clone(),
        tick: None,
    };
    assert!(e.execute(load, &NoProgress).is_err());
    let text = serde_json::to_string(&replay).unwrap();
    assert!(replay_playback::<Dated>(&text, 1).is_err());
    let spec = runtime::clip::ClipSpec {
        from: 0,
        to: 1,
        every: 1,
        size: [8, 8],
    };
    let err = runtime::clip::clip_each::<Dated>(&replay, &spec, |_, _| Ok(())).unwrap_err();
    assert!(err.to_string().contains("version"), "{err}");
}

#[test]
fn app_replay_playback_starts_from_the_replays_context() {
    let replay = launched_replay();
    let text = serde_json::to_string(&replay).unwrap();
    let (mut session, inputs) = replay_playback::<Dated>(&text, 2).unwrap();
    assert_eq!(session.launch(), replay.launch.as_ref());
    let mut tick = 0;
    while let Some(input) = inputs.at(tick) {
        session.step(&input);
        tick += 1;
    }
    assert_eq!(&session.hash().to_hex(), replay.hashes.last().unwrap());
    assert_eq!(session.record(), replay);
}
