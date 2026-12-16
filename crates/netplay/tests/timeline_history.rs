//! Rollback netcode conformance test 10: confirmed history, byte-identical replays, resumed timelines and conflicts.

use fixed::{Fx, WorldPos};
use game::replay::verify;
use game::session::{Session, SessionError, prepare_inputs};
use game::widget::{Anchor, Place};
use game::{
    ConfigError, DrawList, Game, Inputs, PlayerInput, StateHasher, TickCtx, UiAction, UiTree, View,
    WidgetId, buttons,
};
use netplay::{Fingerprint, MatchStart, NetError, PeerId, Roster, SlotInput, Timeline, merge};
use serde::Serialize;

const UI_ROOT: WidgetId = WidgetId::of("hist.root", 0);
const UI_TOGGLE: WidgetId = WidgetId::of("hist.toggle", 0);

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
struct HistState {
    tick: u32,
    acc: u64,
}

struct HistGame;

impl Game for HistGame {
    type Config = u32;
    type State = HistState;
    const NAME: &'static str = "history-probe";
    const TICK_RATE: u32 = 60;

    fn init(bias: &u32, seed: u32) -> Result<HistState, ConfigError> {
        Ok(HistState {
            tick: 0,
            acc: u64::from(*bias) ^ (u64::from(seed) << 32),
        })
    }

    fn tick(state: &mut HistState, inputs: &Inputs, ctx: &mut TickCtx) {
        for s in 0..4 {
            let p = inputs.players[s];
            let step = (p.axis[0] as i64).wrapping_mul(19)
                ^ (p.axis[1] as i64).wrapping_mul(37)
                ^ i64::from(p.buttons).wrapping_mul(11);
            state.acc = state
                .acc
                .wrapping_mul(6364136223846793005)
                .wrapping_add(step as u64)
                .wrapping_add(u64::from(ctx.tick()));
            if p != PlayerInput::default() {
                let pos =
                    WorldPos::from_units(Fx::from_int(s as i32), Fx::from_int(state.tick as i32));
                ctx.emit_at("press", s as u32, i32::from(p.buttons), pos);
            }
        }
        state.tick += 1;
    }

    fn hash(state: &HistState, h: &mut StateHasher) {
        h.write(&state.tick);
        h.write(&state.acc);
    }

    fn draw(_state: &HistState, _out: &mut DrawList) {}

    fn view(_state: &HistState) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::ONE,
        }
    }

    fn ui(_state: &HistState, ui: &mut UiTree) {
        ui.screen(UI_ROOT, Place::screen(Anchor::Center), |n| {
            n.toggle(UI_TOGGLE, "Flag", false);
        });
    }
}

fn make_start(input_delay: u8, prediction: u8) -> MatchStart {
    let host = PeerId(1);
    let guest = PeerId(2);
    let roster = Roster::start(host, &[(host, 1), (guest, 1)]).unwrap();
    MatchStart {
        match_id: 88,
        game: HistGame::NAME.to_string(),
        config: serde_json::json!(13u32),
        seed: 71,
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
fn confirmed_history_is_a_standard_replay() {
    let start = make_start(2, 8);
    let mut tl = Timeline::<HistGame>::new(&start, 0b0001).unwrap();
    let mut plain = Session::<HistGame>::new(13u32, 71, 4).unwrap();

    let mut truth = vec![[SlotInput::default(); 4]; 26];
    for (t, entry) in truth.iter_mut().enumerate().skip(2) {
        entry[0] = inp(
            ((t % 3) as i8) - 1,
            (((t + 1) % 3) as i8) - 1,
            if t % 3 == 0 { buttons::ACTION } else { 0 },
        );
        entry[1] = inp(
            (((t + 2) % 3) as i8) - 1,
            (t % 2) as i8,
            if t % 4 == 0 { buttons::SECONDARY } else { 0 },
        );
    }

    // Drive the timeline with 3-tick late remote inputs so rollbacks happen throughout.
    let total = 20u32;
    for frame in 0..total {
        if frame >= 5 {
            let deliver = frame - 3;
            tl.add_input(1, deliver, truth[deliver as usize][1])
                .unwrap();
        }
        tl.advance_to(frame + 1, &mut |state| {
            vec![truth[(state.tick + 2) as usize][0]]
        });
    }
    for t in (total - 3)..total {
        tl.add_input(1, t, truth[t as usize][1]).unwrap();
    }
    tl.advance_to(total, &mut |_| vec![SlotInput::default()]);
    assert_eq!(tl.confirmed(), Some(total - 1));
    assert!(tl.stats().rollbacks > 0);

    // Step plain session on the same merged inputs.
    for slots in truth.iter().take(total as usize) {
        let (merged, cands) = merge(slots, 0b0011);
        let (prepared, _) = prepare_inputs::<HistGame>(plain.state(), &merged, &cands);
        plain.step(&prepared);
    }

    // record() verifies with verify::<HistGame> and is byte-identical to Session::record().
    let replay = tl.record().expect("full timeline has a replay");
    assert_eq!(verify::<HistGame>(&replay).unwrap(), None);
    let tl_json = serde_json::to_string(&replay).unwrap();
    let plain_json = serde_json::to_string(&plain.record()).unwrap();
    assert_eq!(tl_json, plain_json);

    // to_session() steps to the exact same hashes and record.
    let session = tl.to_session(4).unwrap();
    assert_eq!(session.tick_index(), total);
    assert_eq!(
        serde_json::to_string(&session.record()).unwrap(),
        plain_json
    );

    // history() reports start tick 0 and all confirmed inputs and hashes.
    let (start_tick, hist_inputs, hist_hashes) = tl.history();
    assert_eq!(start_tick, 0);
    assert_eq!(hist_inputs.len(), total as usize);
    assert_eq!(hist_hashes.len(), total as usize);
    let hist_inputs = hist_inputs.to_vec();
    let hist_hashes = hist_hashes.to_vec();
    for (t, &h) in hist_hashes.iter().enumerate() {
        assert_eq!(tl.confirmed_hash(t as u32), Some(h));
    }

    // Identical repeat on a confirmed tick is ignored; conflicting input is NetError::Conflict.
    assert_eq!(tl.add_input(1, 5, truth[5][1]), Ok(()));
    let mut wrong = truth[5][1];
    wrong.player.buttons ^= buttons::START;
    assert_eq!(
        tl.add_input(1, 5, wrong),
        Err(NetError::Conflict { slot: 1, tick: 5 })
    );
    // Pre-filled idle tick 0..D also rejects conflicting input.
    assert_eq!(
        tl.add_input(1, 0, inp(1, 0, 0)),
        Err(NetError::Conflict { slot: 1, tick: 0 })
    );

    // Timeline::resumed starts from a mid-match confirmed state, returns None for record() and
    // SessionError::Resumed for to_session(), and produces identical hashes from the resume tick on.
    let resume_at = 10u32;
    let mut snap_session = tl.to_session(1).unwrap();
    snap_session.seek(resume_at).unwrap();
    let transferred = snap_session.state().clone();

    let mut resumed =
        Timeline::<HistGame>::resumed(&start, 0b0001, resume_at, transferred).unwrap();
    assert_eq!(resumed.confirmed(), Some(resume_at - 1));
    assert_eq!(resumed.record(), None);
    assert!(matches!(
        resumed.to_session(4),
        Err(SessionError::Resumed { start: 10 })
    ));
    resumed
        .add_input(0, resume_at, truth[resume_at as usize][0])
        .unwrap();
    resumed
        .add_input(0, resume_at + 1, truth[(resume_at + 1) as usize][0])
        .unwrap();
    for t in resume_at..total {
        resumed.add_input(1, t, truth[t as usize][1]).unwrap();
    }
    for t in resume_at..total {
        resumed.advance_to(t + 1, &mut |state| {
            vec![truth[(state.tick + 2) as usize][0]]
        });
    }
    let (r_start, r_inputs, r_hashes) = resumed.history();
    assert_eq!(r_start, resume_at);
    assert_eq!(r_inputs, &hist_inputs[resume_at as usize..]);
    assert_eq!(r_hashes, &hist_hashes[resume_at as usize..]);

    // Absent slot on tick 0 (when D >= 1) does not conflict (rules 14, 17).
    assert_eq!(tl.add_input(2, 0, inp(1, 0, buttons::ACTION)), Ok(()));
}

#[test]
fn pruned_history_checks_raw_ui_actions_and_u32_max_boundary() {
    let start = make_start(0, 4);
    let mut tl = Timeline::<HistGame>::new(&start, 0).unwrap();

    // Tick 0: slot 0 submits UiAction::Set(UI_TOGGLE, 5), which UiTree::check canonicalizes to Set(UI_TOGGLE, 1).
    // Slot 1 submits UiAction::Back, which loses arbitration to slot 0.
    let s0_t0 = SlotInput {
        ui: Some(UiAction::Set(UI_TOGGLE, 5)),
        ..SlotInput::default()
    };
    let s1_t0 = SlotInput {
        ui: Some(UiAction::Back),
        ..SlotInput::default()
    };
    tl.add_input(0, 0, s0_t0).unwrap();
    tl.add_input(1, 0, s1_t0).unwrap();
    tl.advance_to(1, &mut |_| Vec::new());

    // Advance past KNOWN_RETAIN_TICKS (256) so ticks 0 and 1 are pruned from `known`.
    for t in 1..270u32 {
        tl.add_input(0, t, SlotInput::default()).unwrap();
        tl.add_input(1, t, SlotInput::default()).unwrap();
        tl.advance_to(t + 1, &mut |_| Vec::new());
    }
    assert_eq!(tl.confirmed(), Some(269));
    // Recorded replay holds the canonicalized Toggle value (1), not raw 5.
    assert_eq!(tl.history().1[0].ui, Some(UiAction::Set(UI_TOGGLE, 1)));

    // Identical repeat of raw canonicalized UI action past 256 ticks succeeds (no false Conflict).
    assert_eq!(tl.add_input(0, 0, s0_t0), Ok(()));
    // Different raw value on tick 0 is a Conflict.
    let mut diff_set = s0_t0;
    diff_set.ui = Some(UiAction::Set(UI_TOGGLE, 1));
    assert_eq!(
        tl.add_input(0, 0, diff_set),
        Err(NetError::Conflict { slot: 0, tick: 0 })
    );
    // Losing slot 1's identical repeat succeeds; changing its UI action is a Conflict.
    assert_eq!(tl.add_input(1, 0, s1_t0), Ok(()));
    assert_eq!(
        tl.add_input(1, 0, SlotInput::default()),
        Err(NetError::Conflict { slot: 1, tick: 0 })
    );
    // Tick 1 had no UI action on either slot: adding a UI action past 256 ticks is a Conflict.
    let spurious_ui = SlotInput {
        ui: Some(UiAction::Back),
        ..SlotInput::default()
    };
    assert_eq!(
        tl.add_input(0, 1, spurious_ui),
        Err(NetError::Conflict { slot: 0, tick: 1 })
    );

    // u32::MAX boundary: resumed at u32::MAX - 1 with D = 2 does not overflow or alias scheduled ticks.
    let near_max = make_start(2, 4);
    let mut hi =
        Timeline::<HistGame>::resumed(&near_max, 0b0001, u32::MAX - 1, HistState::default())
            .unwrap();
    assert_eq!(hi.confirmed(), Some(u32::MAX - 2));
    hi.add_input(0, u32::MAX - 1, SlotInput::default()).unwrap();
    hi.add_input(1, u32::MAX - 1, SlotInput::default()).unwrap();
    let adv = hi.advance_to(u32::MAX, &mut |_| vec![inp(1, 0, buttons::ACTION)]);
    assert_eq!(adv.ran, 1);
    assert_eq!(hi.current_tick(), u32::MAX);
    assert_eq!(hi.confirmed(), Some(u32::MAX - 1));
    // Scheduling for (u32::MAX - 1) + 2 overflowed u32 so slot 0 at u32::MAX was not aliased.
    assert_eq!(hi.add_input(0, u32::MAX, inp(-1, 0, 0)), Ok(()));
}
