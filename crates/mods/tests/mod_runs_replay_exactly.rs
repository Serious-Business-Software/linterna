//! MD-12, conformance test 16: a game with two mods (one using `rand`, `get`, `set` and commands, one that faults
//! at tick 300) runs 1,000 ticks twice with equal hashes, replays, seeks across the fault, saves and loads, and a
//! changed module refuses the replay (mods and runtime content contract, rules 15, 16, 20 and 23).

use content::{ContentLibrary, ContentSet, Limits, Mismatch, Pack};
use game::launch::LaunchContext;
use game::replay::verify_in;
use game::save::{SaveFile, SaveGame};
use game::session::{Session, SessionError};
use game::{ConfigError, DrawList, Game, HashState, Inputs, StateHasher, TickCtx, View, WorldPos};
use mods::{ModApi, ModHost, ModView};
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

static API: LazyLock<ModApi> = LazyLock::new(|| {
    ModApi::new(1)
        .hook("on_tick", &[], false, "Every tick.")
        .fact("score", "The score so far.")
        .command("add", &["amount"], "Adds to the score.")
});

/// A game whose score only its mods change.
struct Modded;

#[derive(Clone, Serialize, Deserialize)]
struct ModdedState {
    score: i64,
    mods: ModHost,
}

impl Game for Modded {
    type Config = u32;
    type State = ModdedState;
    const NAME: &'static str = "modded";
    const TICK_RATE: u32 = 60;

    fn init(_: &u32, _: u32) -> Result<ModdedState, ConfigError> {
        Ok(ModdedState {
            score: 0,
            mods: ModHost::none(),
        })
    }

    fn init_content(
        _: &u32,
        _: u32,
        _: Option<&LaunchContext>,
        content: &ContentSet,
    ) -> Result<ModdedState, ConfigError> {
        Ok(ModdedState {
            score: 0,
            mods: ModHost::new(&API, content),
        })
    }

    fn tick(state: &mut ModdedState, inputs: &Inputs, ctx: &mut TickCtx) {
        let mut view = ModView::new(&API);
        view.set_fact(0, state.score + i64::from(inputs.players[0].buttons));
        let out = state.mods.call(&API, ctx, "on_tick", &[], &view);
        for command in out.commands {
            state.score = state.score.wrapping_add(command.args[0].clamp(-1000, 1000));
        }
    }

    fn hash(state: &ModdedState, h: &mut StateHasher) {
        h.write(&state.score);
        state.mods.hash(h);
    }

    fn draw(_: &ModdedState, _: &mut DrawList) {}

    fn view(_: &ModdedState) -> View {
        View {
            center: WorldPos::default(),
            half_height: game::Fx::ONE,
        }
    }
}

impl SaveGame for Modded {}

const RANDOM: &str = r#"(module
  (import "linterna" "rand" (func $rand (param i32 i32) (result i32)))
  (import "linterna" "get" (func $get (param i32) (result i64)))
  (import "linterna" "set" (func $set (param i32 i64)))
  (import "fact" "score" (func $score (result i64)))
  (import "command" "add" (func $add (param i64)))
  (func (export "on_tick") (local $v i64)
    (local.set $v (i64.add (call $get (i32.const 0))
      (i64.extend_i32_u (i32.and (call $rand (i32.const 1) (i32.const 0)) (i32.const 255)))))
    (call $set (i32.const 0) (i64.rem_u (local.get $v) (i64.const 100003)))
    (call $add (i64.sub (i64.rem_u (local.get $v) (i64.const 7)) (i64.rem_s (call $score) (i64.const 3))))))"#;

const FAULTS_AT_300: &str = r#"(module
  (import "linterna" "tick" (func $tick (result i32)))
  (import "command" "add" (func $add (param i64)))
  (func (export "on_tick")
    (if (i32.eq (call $tick) (i32.const 300)) (then unreachable))
    (call $add (i64.const 1))))"#;

fn pack(first: &[u8], second: &[u8]) -> Pack {
    let manifest = r#"{"format":1,"id":"twomods","version":"1.0.0","game":"modded","title":"Two mods","mods":[
      {"name":"random","module":"mods/random.wasm","api":1},{"name":"faulty","module":"mods/faulty.wasm","api":1}]}"#;
    let files = vec![
        ("mods/random.wasm".to_string(), first.to_vec()),
        ("mods/faulty.wasm".to_string(), second.to_vec()),
    ];
    Pack::from_files("twomods", manifest.as_bytes(), files, &Limits::DEFAULT).unwrap()
}

fn modules() -> [Vec<u8>; 2] {
    [
        wat::parse_str(RANDOM).unwrap(),
        wat::parse_str(FAULTS_AT_300).unwrap(),
    ]
}

fn original() -> Pack {
    let [a, b] = modules();
    pack(&a, &b)
}

fn input(t: u32) -> Inputs {
    let mut input = Inputs::default();
    input.players[0].buttons = (t % 5) as u16;
    input
}

fn session() -> Session<Modded> {
    let set = ContentSet::new("modded", vec![original()], &Limits::DEFAULT).unwrap();
    Session::<Modded>::with_content(0, 11, None, set, 50).unwrap()
}

fn run(s: &mut Session<Modded>, from: u32, to: u32) -> Vec<String> {
    (from..to).map(|t| s.step(&input(t)).to_hex()).collect()
}

/// The hash after 1,000 ticks, committed so other platforms can compare.
const FINAL: &str = "b1450848ba75fcdb";

#[test]
fn two_runs_replays_seeks_and_saves_agree() {
    let mut first = session();
    let hashes = run(&mut first, 0, 1000);
    assert_eq!(run(&mut session(), 0, 1000), hashes);
    assert_eq!(hashes[999], FINAL);
    assert_eq!(first.state().mods.fault(1).map(|f| f.tick), Some(300));
    assert_eq!(first.state().mods.fault(0), None);

    let mut library = ContentLibrary::new();
    library.add(original());
    assert_eq!(
        verify_in::<Modded>(&first.record(), &library).unwrap(),
        None
    );

    first.seek(250).unwrap();
    assert_eq!(
        first.state().mods.fault(1),
        None,
        "seeking back undoes the fault"
    );
    assert_eq!(run(&mut first, 250, 1000), hashes[250..]);

    let mut saving = session();
    run(&mut saving, 0, 500);
    let save = SaveFile::from_json(&SaveFile::of(&saving, 0).unwrap().to_json()).unwrap();
    let mut loaded = save.into_session_in::<Modded>(&library, 50).unwrap();
    assert_eq!(run(&mut loaded, 500, 1000), hashes[500..]);
}

#[test]
fn a_changed_byte_in_either_module_refuses_the_replay() {
    let replay = {
        let mut s = session();
        run(&mut s, 0, 20);
        s.record()
    };
    for which in 0..2 {
        let mut bytes = modules();
        let last = bytes[which].len() - 1;
        bytes[which][last] ^= 1;
        let pack = pack(&bytes[0], &bytes[1]);
        let mut library = ContentLibrary::new();
        library.add(pack);
        let refused = Session::<Modded>::from_replay_in(&replay, &library, 50);
        assert!(matches!(
            refused,
            Err(SessionError::Content(Mismatch::Changed { .. }))
        ));
    }
}
