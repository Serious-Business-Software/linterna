//! Timeline creation, validation, absent-slot input guards and frontier bounds (rules 2, 4, 14, 36).

use fixed::{Fx, WorldPos};
use game::{ConfigError, DrawList, Game, Inputs, PlayerInput, StateHasher, TickCtx, View, buttons};
use netplay::{
    Fingerprint, MatchStart, NetError, PeerId, Roster, SlotInput, Timeline, TimelineStats,
};
use serde::Serialize;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
struct InitState {
    bias: u32,
}

struct InitGame;

impl Game for InitGame {
    type Config = u32;
    type State = InitState;
    const NAME: &'static str = "init-probe";
    const TICK_RATE: u32 = 60;

    fn init(bias: &u32, _seed: u32) -> Result<InitState, ConfigError> {
        Ok(InitState { bias: *bias })
    }

    fn tick(_state: &mut InitState, _inputs: &Inputs, _ctx: &mut TickCtx) {}

    fn hash(state: &InitState, h: &mut StateHasher) {
        h.write(&state.bias);
    }

    fn draw(_state: &InitState, _out: &mut DrawList) {}

    fn view(_state: &InitState) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::ONE,
        }
    }
}

fn make_start(roster: Roster, input_delay: u8, prediction: u8) -> MatchStart {
    MatchStart {
        match_id: 10,
        game: InitGame::NAME.to_string(),
        config: serde_json::json!(5u32),
        seed: 1,
        launch: None,
        roster,
        input_delay,
        prediction,
        checksum_every: 30,
        fingerprint: Fingerprint::default(),
        protocol: 1,
    }
}

#[test]
fn timeline_new_validates_config_and_handles_all_absent_roster_without_hanging() {
    let host = PeerId(1);
    let guest = PeerId(2);
    let roster = Roster::start(host, &[(host, 1), (guest, 1)]).unwrap();

    // D = 0, P = 0 is refused (rule 2).
    assert!(matches!(
        Timeline::<InitGame>::new(&make_start(roster.clone(), 0, 0), 0b0001),
        Err(NetError::Config(_))
    ));

    // Wrong game name and out-of-range local slot bits are refused.
    let mut wrong_game = make_start(roster.clone(), 2, 4);
    wrong_game.game = "other".to_string();
    assert!(matches!(
        Timeline::<InitGame>::new(&wrong_game, 0b0001),
        Err(NetError::Config(_))
    ));
    assert!(matches!(
        Timeline::<InitGame>::new(&make_start(roster.clone(), 2, 4), 0b1_0000),
        Err(NetError::Config(_))
    ));

    // A valid roster whose last present slot drops at tick 1 must not hang Timeline::new when D = 1.
    let mut all_dropped = Roster::start(host, &[(host, 1)]).unwrap();
    all_dropped.set_present(0, 1, false).unwrap();
    let tl_dropped = Timeline::<InitGame>::new(&make_start(all_dropped, 1, 4), 0b0001).unwrap();
    assert_eq!(tl_dropped.current_tick(), 0);
    assert_eq!(tl_dropped.confirmed(), None);
    assert_eq!(tl_dropped.state().bias, 5);
    assert_eq!(tl_dropped.stats(), TimelineStats::default());
}

#[test]
fn timeline_add_input_validates_bounds_and_ignores_absent_slots() {
    let host = PeerId(1);
    let guest = PeerId(2);
    let roster = Roster::start(host, &[(host, 1), (guest, 1)]).unwrap();
    let mut tl = Timeline::<InitGame>::new(&make_start(roster, 2, 4), 0b0001).unwrap();

    // Out-of-range slot and ticks past current + P + 64 are rejected.
    assert_eq!(
        tl.add_input(4, 0, SlotInput::default()),
        Err(NetError::InvalidSlot { slot: 4 })
    );
    assert!(matches!(
        tl.add_input(1, 69, SlotInput::default()),
        Err(NetError::TooFarAhead {
            slot: 1,
            tick: 69,
            max: 68
        })
    ));

    // Absent slot (slot 2) ignores inputs cleanly without error.
    let active = SlotInput {
        player: PlayerInput {
            axis: [1, 0],
            buttons: buttons::ACTION,
        },
        aim: None,
        pointer: None,
        ui: None,
    };
    assert_eq!(tl.add_input(2, 0, active), Ok(()));
    assert_eq!(tl.add_input(2, 5, active), Ok(()));
    assert_eq!(tl.add_input(1, 2, active), Ok(()));
    assert_eq!(tl.confirmed_hash(0), None);
}
