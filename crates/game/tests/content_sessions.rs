//! MD-6a, conformance test 6: a session's content set is part of its identity (mods and runtime content contract,
//! rule 14). A game reads its packs in `init_content` and through `TickCtx::content`; sessions without content behave
//! exactly as before.

use game::content::{ContentSet, Limits, Pack};
use game::replay::GAME_REPLAY_VERSION;
use game::session::{Session, SessionError};
use game::{ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, View, WorldPos};
use serde::Serialize;

/// A game that starts from `start.json` in its packs (or its config) and adds `step.json` (or 1) every tick.
struct Packed;

#[derive(Clone, Serialize)]
struct PackedState {
    value: i64,
    noise: u32,
}

impl Game for Packed {
    type Config = i64;
    type State = PackedState;
    const NAME: &'static str = "packed";
    const TICK_RATE: u32 = 60;

    fn init(config: &i64, seed: u32) -> Result<PackedState, ConfigError> {
        Packed::init_content(config, seed, None, ContentSet::empty_ref())
    }

    fn init_content(
        config: &i64,
        _: u32,
        _: Option<&game::launch::LaunchContext>,
        content: &ContentSet,
    ) -> Result<PackedState, ConfigError> {
        let invalid = |problem: String| ConfigError::Invalid {
            field: "content".into(),
            problem,
        };
        let start = content
            .json::<i64>("start.json")
            .map_err(|e| invalid(e.to_string()))?;
        if *config < 0 && start.is_none() {
            return Err(invalid("a negative config needs start.json".into()));
        }
        Ok(PackedState {
            value: start.unwrap_or(*config),
            noise: 0,
        })
    }

    fn tick(state: &mut PackedState, _: &Inputs, ctx: &mut TickCtx) {
        let step = ctx.content().json::<i64>("step.json").ok().flatten();
        state.value += step.unwrap_or(1);
        state.noise ^= ctx.rand(1, 0);
        if ctx.content().file("log.txt").is_some() {
            ctx.mod_log(0, format!("tick {}", ctx.tick()));
        }
    }

    fn hash(state: &PackedState, h: &mut StateHasher) {
        h.write_u32(state.value as u32);
        h.write_u32((state.value >> 32) as u32);
        h.write_u32(state.noise);
    }

    fn draw(_: &PackedState, _: &mut DrawList) {}

    fn view(_: &PackedState) -> View {
        View {
            center: WorldPos::default(),
            half_height: game::Fx::ONE,
        }
    }
}

fn pack(id: &str, files: &[(&str, &str)]) -> Pack {
    let json =
        format!(r#"{{"format":1,"id":"{id}","version":"1.0.0","game":"packed","title":"T"}}"#);
    let files = files
        .iter()
        .map(|(p, b)| (p.to_string(), b.as_bytes().to_vec()))
        .collect();
    Pack::from_files(id, json.as_bytes(), files, &Limits::DEFAULT).unwrap()
}

fn tough() -> ContentSet {
    let packs = vec![pack("tough", &[("start.json", "100"), ("step.json", "3")])];
    ContentSet::new("packed", packs, &Limits::DEFAULT).unwrap()
}

#[test]
fn content_reaches_init_content_and_every_tick() {
    let mut s = Session::<Packed>::with_content(5, 9, None, tough(), 16).unwrap();
    assert_eq!(s.state().value, 100);
    for _ in 0..10 {
        s.step(&Inputs::default());
    }
    assert_eq!(s.state().value, 130);
    assert_eq!(s.content().manifest().packs[0].id, "tough");
    let mut plain = Session::<Packed>::new(5, 9, 16).unwrap();
    for _ in 0..10 {
        plain.step(&Inputs::default());
    }
    assert_eq!(plain.state().value, 15);
    assert!(plain.content().is_empty());
}

#[test]
fn seeking_and_relaunching_keep_the_content() {
    let mut s = Session::<Packed>::with_content(5, 9, None, tough(), 16).unwrap();
    let hashes: Vec<_> = (0..200).map(|_| s.step(&Inputs::default())).collect();
    assert_eq!(s.seek(120).unwrap(), hashes[119]);
    assert_eq!(s.seek(50).unwrap(), hashes[49]);
    for hash in &hashes[50..120] {
        assert_eq!(s.step(&Inputs::default()), *hash);
    }
    let again = s.relaunched(None).unwrap();
    assert!(again.content().ptr_eq(s.content()));
    assert_eq!(again.state().value, 100);
    let mut unrecorded = Session::<Packed>::unrecorded_in(5, 9, tough()).unwrap();
    for hash in &hashes[..30] {
        assert_eq!(unrecorded.step(&Inputs::default()), *hash);
    }
}

#[test]
fn the_empty_set_changes_nothing() {
    let mut old = Session::<Packed>::new(5, 9, 16).unwrap();
    let mut new = Session::<Packed>::with_content(5, 9, None, ContentSet::empty(), 16).unwrap();
    let mut json =
        Session::<Packed>::from_json_in(5.into(), 9, None, ContentSet::empty(), 16).unwrap();
    for _ in 0..100 {
        let h = old.step(&Inputs::default());
        assert_eq!(new.step(&Inputs::default()), h);
        assert_eq!(json.step(&Inputs::default()), h);
    }
    let replay = serde_json::to_value(new.record()).unwrap();
    assert!(replay.get("content").is_none(), "{replay}");
    assert_eq!(new.record().version, GAME_REPLAY_VERSION);
    assert_eq!(new.record(), old.record());
}

#[test]
fn resume_in_checks_the_config_with_the_content() {
    let state = Session::<Packed>::with_content(-1, 9, None, tough(), 16)
        .unwrap()
        .state()
        .clone();
    let resumed =
        Session::<Packed>::resume_in((-1).into(), 9, 40, state.clone(), None, tough(), 16);
    assert_eq!(resumed.unwrap().start_tick(), 40);
    let without = Session::<Packed>::resume((-1).into(), 9, 40, state, 16);
    assert!(matches!(without, Err(SessionError::Config(_))));
}

#[test]
fn mod_logs_are_presentation_only() {
    let packs = vec![pack("logs", &[("log.txt", "yes")])];
    let set = ContentSet::new("packed", packs, &Limits::DEFAULT).unwrap();
    let mut s = Session::<Packed>::with_content(5, 9, None, set, 16).unwrap();
    s.step(&Inputs::default());
    s.step(&Inputs::default());
    assert_eq!(s.mod_logs(), &[(0, "tick 1".to_string())]);
    let mut plain = Session::<Packed>::new(5, 9, 16).unwrap();
    plain.step(&Inputs::default());
    let logged = s.seek(1).unwrap();
    assert!(s.mod_logs().is_empty());
    assert_eq!(logged, plain.hash());
    let text = serde_json::to_string(&s.record()).unwrap();
    assert!(!text.contains("tick 1"), "{text}");
}
