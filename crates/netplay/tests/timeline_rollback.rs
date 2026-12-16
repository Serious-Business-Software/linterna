//! Rollback netcode conformance test 8: rollback from the earliest wrong tick and confirmed event emission.

use fixed::{Fx, WorldPos};
use game::session::{Session, prepare_inputs};
use game::widget::{Anchor, Place};
use game::{
    ConfigError, DrawList, Game, Inputs, PlayerInput, StateHasher, TickCtx, UiAction, UiTree, View,
    WidgetId, buttons,
};
use netplay::{Fingerprint, MatchStart, PeerId, Roster, SlotInput, TickEventsAt, Timeline, merge};
use serde::Serialize;

const ROOT: WidgetId = WidgetId::of("rb.root", 0);
const GATE_BTN: WidgetId = WidgetId::of("rb.gate", 0);

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
struct RbState {
    tick: u32,
    acc: u64,
    gate_open: bool,
    activated: u32,
}

struct RbGame;

impl Game for RbGame {
    type Config = u32;
    type State = RbState;
    const NAME: &'static str = "rollback-probe";
    const TICK_RATE: u32 = 60;

    fn init(bias: &u32, seed: u32) -> Result<RbState, ConfigError> {
        Ok(RbState {
            tick: 0,
            acc: u64::from(*bias) ^ (u64::from(seed) << 32),
            gate_open: false,
            activated: 0,
        })
    }

    fn tick(state: &mut RbState, inputs: &Inputs, ctx: &mut TickCtx) {
        for s in 0..4 {
            let p = inputs.players[s];
            let step = (p.axis[0] as i64).wrapping_mul(13)
                ^ (p.axis[1] as i64).wrapping_mul(29)
                ^ i64::from(p.buttons).wrapping_mul(7);
            state.acc = state
                .acc
                .wrapping_mul(6364136223846793005)
                .wrapping_add(step as u64)
                .wrapping_add(u64::from(ctx.tick()));
            if (p.buttons & buttons::ACTION) != 0 {
                state.gate_open = true;
            }
            if p != PlayerInput::default() {
                let pos =
                    WorldPos::from_units(Fx::from_int(s as i32), Fx::from_int(state.tick as i32));
                ctx.emit_at("press", s as u32, i32::from(p.buttons), pos);
            }
        }
        if inputs.ui == Some(UiAction::Activate(GATE_BTN)) {
            state.activated += 1;
            ctx.emit("ui", inputs.ui_player() as u32, state.activated as i32);
        }
        state.tick += 1;
    }

    fn hash(state: &RbState, h: &mut StateHasher) {
        h.write(&state.tick);
        h.write(&state.acc);
        h.write(&state.gate_open);
        h.write(&state.activated);
    }

    fn draw(_state: &RbState, _out: &mut DrawList) {}

    fn view(_state: &RbState) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::ONE,
        }
    }

    fn ui(state: &RbState, ui: &mut UiTree) {
        ui.screen(ROOT, Place::screen(Anchor::Center), |n| {
            n.button(GATE_BTN, "Gate").enabled(state.gate_open);
        });
    }
}

fn make_start(input_delay: u8, prediction: u8) -> MatchStart {
    let host = PeerId(1);
    let guest = PeerId(2);
    let roster = Roster::start(host, &[(host, 1), (guest, 1)]).unwrap();
    MatchStart {
        match_id: 77,
        game: RbGame::NAME.to_string(),
        config: serde_json::json!(11u32),
        seed: 55,
        launch: None,
        roster,
        input_delay,
        prediction,
        checksum_every: 30,
        fingerprint: Fingerprint::default(),
        protocol: 1,
    }
}

fn inp(x: i8, y: i8, btns: u16) -> SlotInput {
    SlotInput {
        player: PlayerInput {
            axis: [x, y],
            buttons: btns,
        },
        aim: None,
        pointer: None,
        ui: None,
    }
}

#[test]
fn timeline_rolls_back_from_the_earliest_wrong_tick() {
    let start = make_start(2, 8);
    let mut tl = Timeline::<RbGame>::new(&start, 0b0001).unwrap();
    let mut plain = Session::<RbGame>::new(11u32, 55, 8).unwrap();

    // Script 14 ticks of true inputs (ticks 0..2 are idle).
    let mut truth = vec![[SlotInput::default(); 4]; 16];
    truth[2][0] = inp(1, 0, 0);
    truth[2][1] = inp(0, 0, 0); // matches idle prediction
    truth[3][0] = inp(0, 1, 0);
    truth[3][1] = inp(-1, 0, buttons::ACTION); // wrong vs idle prediction; opens UI gate
    truth[4][0] = SlotInput {
        ui: Some(UiAction::Activate(GATE_BTN)),
        ..inp(1, 0, 0)
    };
    truth[4][1] = inp(-1, 0, buttons::ACTION); // matches repeat of tick 3 after rollback
    truth[5][0] = inp(0, -1, 0);
    truth[5][1] = inp(1, 1, buttons::SECONDARY); // second late correction in same frame
    for (t, entry) in truth.iter_mut().enumerate().skip(6) {
        entry[0] = inp(((t % 3) as i8) - 1, 0, 0);
        entry[1] = inp(0, ((t % 3) as i8) - 1, buttons::SECONDARY);
    }

    let mut all_confirmed: Vec<TickEventsAt> = Vec::new();

    // Advance ticks 0..7 with slot 1 silent from tick 2 onward (ticks 2..7 predicted as idle).
    for t in 0..7u32 {
        let adv = tl.advance_to(t + 1, &mut |_| vec![truth[(t + 2) as usize][0]]);
        assert_eq!(adv.ran, 1);
        assert_eq!(adv.reran, 0);
        let evs = tl.take_events();
        assert_eq!(evs.len(), 1);
        assert_eq!(evs[0].tick, t);
        assert_eq!(evs[0].confirmed, t < 2);
        all_confirmed.extend(tl.take_confirmed_events());
    }
    assert_eq!(tl.confirmed(), Some(1));
    assert_eq!(tl.current_tick(), 7);
    assert_eq!(all_confirmed.len(), 2);

    // Tick 2 arrives matching prediction (idle): confirms with zero re-run and emits confirmed events once.
    tl.add_input(1, 2, truth[2][1]).unwrap();
    let adv_match = tl.advance_to(7, &mut |_| unreachable!("no new ticks requested"));
    assert_eq!(adv_match.ran, 0);
    assert_eq!(adv_match.reran, 0);
    assert_eq!(adv_match.rolled_back_from, None);
    assert_eq!(tl.confirmed(), Some(2));
    assert_eq!(tl.stats().rollbacks, 0);
    assert_eq!(tl.take_events().len(), 0);
    all_confirmed.extend(tl.take_confirmed_events());
    assert_eq!(all_confirmed.len(), 3);
    assert_eq!(all_confirmed[2].tick, 2);
    assert!(all_confirmed[2].confirmed);

    // Two late wrong inputs arrive before a single advance_to (ticks 3 and 5; tick 4 also arrives):
    // must cause one rollback from the earliest wrong tick (tick 3), re-running ticks 3..7 (4 ticks).
    tl.add_input(1, 5, truth[5][1]).unwrap();
    tl.add_input(1, 3, truth[3][1]).unwrap();
    tl.add_input(1, 4, truth[4][1]).unwrap();
    let adv_rb = tl.advance_to(8, &mut |_| vec![truth[9][0]]);
    assert_eq!(adv_rb.rolled_back_from, Some(3));
    assert_eq!(adv_rb.reran, 4);
    assert_eq!(adv_rb.ran, 1);
    assert!(adv_rb.ran + adv_rb.reran <= 2 * 8 + 1);
    assert_eq!(tl.stats().rollbacks, 1);
    assert_eq!(tl.stats().deepest_rollback, 4);
    assert_eq!(tl.stats().ticks_rerun, 4);
    assert_eq!(tl.confirmed(), Some(5));
    // Re-running tick 3 opened the gate, so tick 4's UI Activate(GATE_BTN) passed.
    assert_eq!(tl.state().activated, 1);
    all_confirmed.extend(tl.take_confirmed_events());

    // Deliver ticks 6..12 and advance to 12.
    for t in 6..12u32 {
        tl.add_input(1, t, truth[t as usize][1]).unwrap();
    }
    let adv_end = tl.advance_to(12, &mut |state| vec![truth[(state.tick + 2) as usize][0]]);
    assert_eq!(adv_end.ran, 4);
    all_confirmed.extend(tl.take_confirmed_events());
    assert_eq!(tl.confirmed(), Some(11));

    // Every tick 0..12 appeared in take_confirmed_events exactly once in tick order,
    // and every confirmed hash and event list matches a plain Session on the merged inputs.
    assert_eq!(all_confirmed.len(), 12);
    for (t, slots) in truth.iter().enumerate().take(12) {
        let (merged, cands) = merge(slots, 0b0011);
        let (prepared, _) = prepare_inputs::<RbGame>(plain.state(), &merged, &cands);
        let expected_hash = plain.step(&prepared);
        assert_eq!(tl.confirmed_hash(t as u32), Some(expected_hash));
        assert_eq!(all_confirmed[t].tick, t as u32);
        assert!(all_confirmed[t].confirmed);
        assert_eq!(all_confirmed[t].events.as_slice(), plain.events());
    }
    assert!(tl.take_confirmed_events().is_empty());
}
