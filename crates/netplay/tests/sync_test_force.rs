//! Lane 2 review fixes (RN-6d): forced rollback through reconcile_ring, event/position checks in
//! sync_test, and refusal when rolling back deeper than the prediction window.

use fixed::{Fx, WorldPos};
use game::{ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, View};
use netplay::conformance::Counter;
use netplay::start::{DEFAULT_CHECKSUM_EVERY, MAX_PREDICTION, PROTOCOL_VERSION};
use netplay::{
    Fingerprint, InputScript, MatchStart, NetError, PeerId, Roster, SlotInput, SyncFailure,
    Timeline, sync_test,
};
use serde::Serialize;
use serde_json::json;

fn make_start(prediction: u8) -> MatchStart {
    let host = PeerId(1);
    let roster = Roster::start(host, &[(host, 2)]).unwrap();
    MatchStart {
        match_id: 9,
        game: Counter::NAME.to_string(),
        config: json!(null),
        seed: 7,
        launch: None,
        roster,
        input_delay: 0,
        prediction,
        checksum_every: DEFAULT_CHECKSUM_EVERY,
        fingerprint: Fingerprint::default(),
        protocol: PROTOCOL_VERSION,
    }
}

#[test]
fn force_rollback_uses_reconcile_ring_and_refuses_deeper_than_window() {
    let p: u8 = 4;
    let mut tl = Timeline::<Counter>::new(&make_start(p), 0).unwrap();

    // Confirm tick 0 and tick 1 (both slots known).
    for tick in 0..2 {
        tl.add_input(0, tick, SlotInput::default()).unwrap();
        tl.add_input(1, tick, SlotInput::default()).unwrap();
    }
    let adv = tl.advance_to(2, &mut |_| Vec::new());
    assert_eq!(adv.ran, 2);
    assert_eq!(tl.confirmed(), Some(1));

    // Advance P ticks speculatively (ticks 2, 3, 4, 5) with slot 1 missing.
    for tick in 2..6 {
        tl.add_input(0, tick, SlotInput::default()).unwrap();
    }
    let adv = tl.advance_to(6, &mut |_| Vec::new());
    assert_eq!(adv.ran, 4);
    assert_eq!(tl.current_tick(), 6);
    assert_eq!(tl.confirmed(), Some(1));

    // Asking to roll back one tick deeper than the P-tick ring (tick 1 is already confirmed) is refused.
    let err = tl.force_rollback_from(1).unwrap_err();
    assert_eq!(
        err,
        NetError::RollbackOutOfWindow {
            tick: 1,
            oldest_in_ring: Some(2),
            current: 6,
        }
    );
    // Asking to roll back to current_tick (not yet simulated) is also refused.
    let future_err = tl.force_rollback_from(6).unwrap_err();
    assert_eq!(
        future_err,
        NetError::RollbackOutOfWindow {
            tick: 6,
            oldest_in_ring: Some(2),
            current: 6,
        }
    );
    assert_eq!(tl.stats().rollbacks, 0);

    // Forcing rollback at the oldest ring tick (depth == P == 4) runs through advance_to/reconcile_ring
    // even when slot 1's real input matches the idle prediction.
    tl.force_rollback_from(2).unwrap();
    tl.add_input(1, 2, SlotInput::default()).unwrap();
    let adv = tl.advance_to(6, &mut |_| Vec::new());
    assert_eq!(adv.ran, 0);
    assert_eq!(adv.reran, 4);
    assert_eq!(adv.rolled_back_from, Some(2));
    assert_eq!(tl.confirmed(), Some(2));
    assert_eq!(tl.stats().rollbacks, 1);
    assert_eq!(tl.stats().deepest_rollback, 4);

    // sync_test refuses a rollback one tick deeper than MAX_PREDICTION.
    let script = InputScript::new(99);
    let too_deep = u32::from(MAX_PREDICTION) + 1;
    let err = sync_test::<Counter>(json!(null), 7, 32, too_deep, &script).unwrap_err();
    assert!(
        matches!(err, SyncFailure::Setup(ref msg) if msg.contains(&too_deep.to_string())),
        "expected Setup refusal for depth {too_deep}, got {err:?}"
    );
}

#[derive(Debug, Default, Serialize)]
struct BrokenPosState {
    tick: u32,
    lost_on_clone: i32,
}

impl Clone for BrokenPosState {
    fn clone(&self) -> Self {
        BrokenPosState {
            tick: self.tick,
            lost_on_clone: 0,
        }
    }
}

struct BrokenPosGame;

impl Game for BrokenPosGame {
    type Config = ();
    type State = BrokenPosState;
    const NAME: &'static str = "broken-pos";
    const TICK_RATE: u32 = 60;

    fn init(_config: &(), _seed: u32) -> Result<BrokenPosState, ConfigError> {
        Ok(BrokenPosState::default())
    }

    fn tick(state: &mut BrokenPosState, _inputs: &Inputs, ctx: &mut TickCtx) {
        state.tick += 1;
        state.lost_on_clone += 1;
        let pos = WorldPos::from_units(Fx::from_int(state.lost_on_clone), Fx::ZERO);
        ctx.emit_at("ping", 0, 1, pos);
    }

    fn hash(state: &BrokenPosState, h: &mut StateHasher) {
        h.write(&state.tick);
    }

    fn draw(_state: &BrokenPosState, _out: &mut DrawList) {}

    fn view(_state: &BrokenPosState) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::ONE,
        }
    }
}

#[test]
fn sync_test_catches_event_position_divergence() {
    let script = InputScript::new(123);
    let err = sync_test::<BrokenPosGame>(json!(null), 1, 10, 2, &script).unwrap_err();
    assert_eq!(
        err,
        SyncFailure::Diverged {
            tick: 1,
            what: "events",
        }
    );
}
