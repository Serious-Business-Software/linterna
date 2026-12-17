//! RN-10c-2: detailed sync_test failure reporting first differing event index and slot/id.

use fixed::{Fx, WorldPos};
use game::{ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, View};
use netplay::{InputScript, SyncDetail, sync_test_detailed};
use serde::Serialize;
use serde_json::json;

#[derive(Debug, Default, Serialize)]
struct SecondEventDivergesState {
    tick: u32,
    lost: u32,
}

impl Clone for SecondEventDivergesState {
    fn clone(&self) -> Self {
        Self {
            tick: self.tick,
            lost: 0,
        }
    }
}

struct SecondEventDivergesGame;

impl Game for SecondEventDivergesGame {
    type Config = ();
    type State = SecondEventDivergesState;
    const NAME: &'static str = "second-event-diverges";
    const TICK_RATE: u32 = 60;

    fn init(_config: &(), _seed: u32) -> Result<Self::State, ConfigError> {
        Ok(Self::State::default())
    }

    fn tick(state: &mut Self::State, _inputs: &Inputs, ctx: &mut TickCtx) {
        state.tick += 1;
        state.lost += 1;
        // Event 0 matches across rollback; event 1 diverges on rollback.
        ctx.emit("stable", 0, state.tick as i32);
        ctx.emit("unstable", 2, state.lost as i32);
    }

    fn hash(state: &Self::State, h: &mut StateHasher) {
        h.write(&state.tick);
    }

    fn draw(_state: &Self::State, _out: &mut DrawList) {}

    fn view(_state: &Self::State) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::ONE,
        }
    }
}

#[test]
fn sync_test_detailed_reports_first_differing_event_index() {
    let script = InputScript::new(77);
    let err =
        sync_test_detailed::<SecondEventDivergesGame>(json!(null), 1, 10, 2, &script).unwrap_err();
    match err {
        SyncDetail::EventsDiverged {
            tick,
            event_index,
            slot_or_id,
        } => {
            assert_eq!(tick, 1);
            assert_eq!(event_index, 1, "event 0 matched; event 1 is the first diff");
            assert_eq!(slot_or_id, Some(2));
        }
        other => panic!("expected EventsDiverged, got {other:?}"),
    }
}
