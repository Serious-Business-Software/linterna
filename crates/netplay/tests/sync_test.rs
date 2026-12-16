//! Rollback netcode conformance tests 11 and 12: sync_test on engine games and detection of state/clone bugs.

use fixed::{Fx, WorldPos};
use game::{ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, View};
use netplay::conformance::Counter;
use netplay::start::DEFAULT_PREDICTION;
use netplay::{InputScript, SyncFailure, fingerprint, sync_test};
use physics::fixture::{FixtureConfig, PhysicsFixture};
use pong::{Controller, Pong, PongConfig};
use samples::tag::{Tag, TagConfig};
use serde::Serialize;
use serde_json::json;
use std::sync::atomic::{AtomicU32, Ordering};

#[test]
fn sync_test_passes_for_engine_games() {
    let script = InputScript::new(0x5A17_C0DE_1234_5678);
    let p = u32::from(DEFAULT_PREDICTION);
    let depths = [1, 2, p, p + 1];

    // Counter
    for depth in depths {
        assert_eq!(
            sync_test::<Counter>(json!(null), 7, 60, depth, &script),
            Ok(()),
            "Counter failed sync_test at depth {depth}"
        );
    }

    // Pong with both sides Human (contract Conformance tests header).
    let pong_cfg = serde_json::to_value(PongConfig {
        p1: Controller::Human,
        p2: Controller::Human,
        ..PongConfig::default()
    })
    .unwrap();
    for depth in depths {
        assert_eq!(
            sync_test::<Pong>(pong_cfg.clone(), 11, 60, depth, &script),
            Ok(()),
            "Pong failed sync_test at depth {depth}"
        );
    }
    // Print Pong's fingerprint for the LOG (not pinned in this test).
    let pong_fp = fingerprint::<Pong>(pong_cfg, 1, None).unwrap();
    eprintln!(
        "Pong fingerprint (seed 1, both Human): {}",
        pong_fp.to_hex()
    );

    // Tag
    let tag_cfg = serde_json::to_value(TagConfig::default()).unwrap();
    for depth in depths {
        assert_eq!(
            sync_test::<Tag>(tag_cfg.clone(), 13, 60, depth, &script),
            Ok(()),
            "Tag failed sync_test at depth {depth}"
        );
    }

    // PhysicsFixture
    let phys_cfg = serde_json::to_value(FixtureConfig::default()).unwrap();
    for depth in depths {
        assert_eq!(
            sync_test::<PhysicsFixture>(phys_cfg.clone(), 17, 40, depth, &script),
            Ok(()),
            "PhysicsFixture failed sync_test at depth {depth}"
        );
    }
}

#[derive(Debug, Default, Serialize)]
struct BrokenCloneState {
    tick: u32,
    lost_on_clone: u32,
}

impl Clone for BrokenCloneState {
    fn clone(&self) -> Self {
        BrokenCloneState {
            tick: self.tick,
            lost_on_clone: 0,
        }
    }
}

struct BrokenCloneGame;

impl Game for BrokenCloneGame {
    type Config = ();
    type State = BrokenCloneState;
    const NAME: &'static str = "broken-clone";
    const TICK_RATE: u32 = 60;

    fn init(_config: &(), _seed: u32) -> Result<BrokenCloneState, ConfigError> {
        Ok(BrokenCloneState::default())
    }

    fn tick(state: &mut BrokenCloneState, _inputs: &Inputs, _ctx: &mut TickCtx) {
        state.tick += 1;
        state.lost_on_clone += 1;
    }

    fn hash(state: &BrokenCloneState, h: &mut StateHasher) {
        h.write(&state.tick);
        h.write(&state.lost_on_clone);
    }

    fn draw(_state: &BrokenCloneState, _out: &mut DrawList) {}

    fn view(_state: &BrokenCloneState) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::ONE,
        }
    }
}

static EXTERNAL_CALLS: AtomicU32 = AtomicU32::new(0);

#[derive(Clone, Debug, Default, Serialize)]
struct StaticReadState {
    acc: u32,
}

struct StaticReadGame;

impl Game for StaticReadGame {
    type Config = ();
    type State = StaticReadState;
    const NAME: &'static str = "static-read";
    const TICK_RATE: u32 = 60;

    fn init(_config: &(), _seed: u32) -> Result<StaticReadState, ConfigError> {
        Ok(StaticReadState::default())
    }

    fn tick(state: &mut StaticReadState, _inputs: &Inputs, _ctx: &mut TickCtx) {
        let count = EXTERNAL_CALLS.fetch_add(1, Ordering::Relaxed);
        state.acc = state.acc.wrapping_add(count);
    }

    fn hash(state: &StaticReadState, h: &mut StateHasher) {
        h.write(&state.acc);
    }

    fn draw(_state: &StaticReadState, _out: &mut DrawList) {}

    fn view(_state: &StaticReadState) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::ONE,
        }
    }
}

#[derive(Debug, Default, Serialize)]
struct BrokenEventState {
    tick: u32,
    lost_flag: u32,
}

impl Clone for BrokenEventState {
    fn clone(&self) -> Self {
        BrokenEventState {
            tick: self.tick,
            lost_flag: 0,
        }
    }
}

struct BrokenEventGame;

impl Game for BrokenEventGame {
    type Config = ();
    type State = BrokenEventState;
    const NAME: &'static str = "broken-event";
    const TICK_RATE: u32 = 60;

    fn init(_config: &(), _seed: u32) -> Result<BrokenEventState, ConfigError> {
        Ok(BrokenEventState::default())
    }

    fn tick(state: &mut BrokenEventState, _inputs: &Inputs, ctx: &mut TickCtx) {
        state.tick += 1;
        state.lost_flag += 1;
        ctx.emit("flag", 0, state.lost_flag as i32);
    }

    fn hash(state: &BrokenEventState, h: &mut StateHasher) {
        // Deliberately omit `lost_flag` from the state hash so only events diverge.
        h.write(&state.tick);
    }

    fn draw(_state: &BrokenEventState, _out: &mut DrawList) {}

    fn view(_state: &BrokenEventState) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::ONE,
        }
    }
}

#[test]
fn sync_test_catches_a_state_clone_bug() {
    let script = InputScript::new(42);

    // Clone drops `lost_on_clone`: tick 0 starts at 0 so passes, tick 1 restores 0 instead of 1 and diverges.
    let clone_err = sync_test::<BrokenCloneGame>(json!(null), 1, 10, 2, &script).unwrap_err();
    assert_eq!(
        clone_err,
        SyncFailure::Diverged {
            tick: 1,
            what: "hash"
        }
    );

    // Static external counter diverges on the first tick (tick 0).
    let static_err = sync_test::<StaticReadGame>(json!(null), 1, 10, 2, &script).unwrap_err();
    assert_eq!(
        static_err,
        SyncFailure::Diverged {
            tick: 0,
            what: "hash"
        }
    );

    // Event-only divergence is reported with what == "events" and the first differing tick.
    let event_err = sync_test::<BrokenEventGame>(json!(null), 1, 10, 2, &script).unwrap_err();
    assert_eq!(
        event_err,
        SyncFailure::Diverged {
            tick: 1,
            what: "events"
        }
    );
}
