//! Rollback netcode conformance tests 7 and 9: timeline advancing, input delay, prediction and stalls.

use fixed::{Fx, WorldPos};
use game::session::{Session, prepare_inputs};
use game::{ConfigError, DrawList, Game, Inputs, PlayerInput, StateHasher, TickCtx, View, buttons};
use netplay::{Fingerprint, MatchStart, NetError, PeerId, Roster, SlotInput, Timeline, merge};
use serde::Serialize;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
struct ProbeState {
    tick: u32,
    acc: u64,
    last_present: u8,
}

struct ProbeGame;

impl Game for ProbeGame {
    type Config = u32;
    type State = ProbeState;
    const NAME: &'static str = "probe";
    const TICK_RATE: u32 = 60;

    fn init(bias: &u32, seed: u32) -> Result<ProbeState, ConfigError> {
        Ok(ProbeState {
            tick: 0,
            acc: u64::from(*bias) ^ (u64::from(seed) << 32),
            last_present: 0,
        })
    }

    fn tick(state: &mut ProbeState, inputs: &Inputs, ctx: &mut TickCtx) {
        let mut present = 0u8;
        for s in 0..4 {
            if inputs.connected(s) {
                present |= 1 << s;
            }
            let p = inputs.players[s];
            let step = (p.axis[0] as i64).wrapping_mul(17)
                ^ (p.axis[1] as i64).wrapping_mul(31)
                ^ i64::from(p.buttons);
            state.acc = state
                .acc
                .wrapping_mul(6364136223846793005)
                .wrapping_add(step as u64)
                .wrapping_add(u64::from(ctx.tick()));
            if p != PlayerInput::default() {
                ctx.emit("input", s as u32, i32::from(p.buttons));
            }
        }
        state.last_present = present;
        state.tick += 1;
    }

    fn hash(state: &ProbeState, h: &mut StateHasher) {
        h.write(&state.tick);
        h.write(&state.acc);
        h.write(&state.last_present);
    }

    fn draw(_state: &ProbeState, _out: &mut DrawList) {}

    fn view(_state: &ProbeState) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::ONE,
        }
    }
}

fn two_player_start(input_delay: u8, prediction: u8) -> MatchStart {
    let host = PeerId(1);
    let guest = PeerId(2);
    let roster = Roster::start(host, &[(host, 1), (guest, 1)]).unwrap();
    MatchStart {
        match_id: 42,
        game: ProbeGame::NAME.to_string(),
        config: serde_json::json!(7u32),
        seed: 99,
        launch: None,
        roster,
        input_delay,
        prediction,
        checksum_every: 30,
        fingerprint: Fingerprint::default(),
        protocol: 1,
    }
}

fn slot_input(axis_x: i8, axis_y: i8, btns: u16) -> SlotInput {
    SlotInput {
        player: PlayerInput {
            axis: [axis_x, axis_y],
            buttons: btns,
        },
        aim: None,
        pointer: None,
        ui: None,
    }
}

#[test]
fn timeline_without_latency_never_rolls_back() {
    let start = two_player_start(2, 6);
    let mut tl = Timeline::<ProbeGame>::new(&start, 0b0001).unwrap();
    let mut plain = Session::<ProbeGame>::new(7u32, 99, 16).unwrap();

    // Ticks 0..D are known idle from the start; remote slot 1 inputs arrive before each tick runs.
    let mut all_slots: Vec<[SlotInput; 4]> = vec![[SlotInput::default(); 4]; 40];
    for (t, entry) in all_slots.iter_mut().enumerate().skip(2) {
        entry[0] = slot_input(
            ((t % 3) as i8) - 1,
            (((t + 1) % 3) as i8) - 1,
            if t % 4 == 0 { buttons::ACTION } else { 0 },
        );
        entry[1] = slot_input(
            (((t + 2) % 3) as i8) - 1,
            (t % 2) as i8,
            if t % 5 == 0 { buttons::SECONDARY } else { 0 },
        );
    }

    for (t, slots) in all_slots.iter().enumerate().take(32) {
        if t >= 2 {
            tl.add_input(1, t as u32, slots[1]).unwrap();
        }
        let target = (t as u32) + 1;
        let expected_before = t as u32;
        let adv = tl.advance_to(target, &mut |state| {
            assert_eq!(
                state.tick, expected_before,
                "sampler must see the state before tick {expected_before}"
            );
            let sched = (t + 2).min(all_slots.len() - 1);
            vec![all_slots[sched][0]]
        });
        assert_eq!(adv.ran, 1);
        assert_eq!(adv.reran, 0);
        assert_eq!(adv.rolled_back_from, None);
        assert!(!adv.stalled);

        let (merged, cands) = merge(slots, 0b0011);
        let (prepared, _) = prepare_inputs::<ProbeGame>(plain.state(), &merged, &cands);
        let expected_hash = plain.step(&prepared);
        assert_eq!(tl.confirmed(), Some(t as u32));
        assert_eq!(tl.confirmed_hash(t as u32), Some(expected_hash));
    }

    let stats = tl.stats();
    assert_eq!(stats.ticks_run, 32);
    assert_eq!(stats.ticks_rerun, 0);
    assert_eq!(stats.rollbacks, 0);
    assert_eq!(stats.deepest_rollback, 0);
    assert_eq!(stats.stalls, 0);
}

#[test]
fn timeline_stalls_at_the_prediction_window() {
    // D = 0, P = 0 is refused at creation (rule 2).
    let zero_both = two_player_start(0, 0);
    assert!(matches!(
        Timeline::<ProbeGame>::new(&zero_both, 0b0001),
        Err(NetError::Config(_))
    ));

    // With one slot silent (D = 2, P = 4), ticks 0..2 are confirmed idle and exactly P = 4 speculative ticks run
    // past the confirmed frontier (ticks 2, 3, 4, 5), then the next advance_to stalls.
    let p: u32 = 4;
    let start = two_player_start(2, p as u8);
    let mut tl = Timeline::<ProbeGame>::new(&start, 0b0001).unwrap();
    let mut sampled_ticks = Vec::new();
    for frame in 1..=6u32 {
        let adv = tl.advance_to(frame, &mut |state| {
            sampled_ticks.push(state.tick);
            vec![slot_input(1, 0, buttons::ACTION)]
        });
        assert_eq!(adv.ran, 1);
        assert_eq!(adv.reran, 0);
        assert!(!adv.stalled);
        assert!(adv.ran <= p + 1);
        assert!(adv.ran + adv.reran <= 2 * p + 1);
    }
    assert_eq!(tl.confirmed(), Some(1));
    assert_eq!(tl.current_tick(), 6);
    assert_eq!(sampled_ticks, vec![0, 1, 2, 3, 4, 5]);

    // Next advance_to stalls: same state, sampler not called.
    let state_before_stall = tl.state().clone();
    let stall = tl.advance_to(7, &mut |state| {
        sampled_ticks.push(state.tick);
        vec![slot_input(1, 0, 0)]
    });
    assert_eq!(stall.ran, 0);
    assert_eq!(stall.reran, 0);
    assert!(stall.stalled);
    assert_eq!(tl.state(), &state_before_stall);
    assert_eq!(sampled_ticks, vec![0, 1, 2, 3, 4, 5]);
    assert_eq!(tl.stats().stalls, 1);

    // Asking advance_to for 100 ticks runs at most P + 1 new ticks and at most 2P + 1 ticks in all.
    let cap_start = two_player_start(2, 4);
    let mut cap_tl = Timeline::<ProbeGame>::new(&cap_start, 0b0001).unwrap();
    for t in 2..40u32 {
        cap_tl.add_input(1, t, slot_input(0, 1, 0)).unwrap();
    }
    let big = cap_tl.advance_to(100, &mut |_| vec![slot_input(1, 0, 0)]);
    assert_eq!(big.ran, 5, "cap is P + 1 = 5");
    assert!(big.ran + big.reran <= 2 * 4 + 1);
    assert!(!big.stalled);
    assert_eq!(cap_tl.current_tick(), 5);

    // D = 1, P = 0: runs tick 0 at once, stalls on tick 1 until remote input arrives, then runs one tick per call.
    let lockstep = two_player_start(1, 0);
    let mut ls = Timeline::<ProbeGame>::new(&lockstep, 0b0001).unwrap();
    let mut ls_samples = Vec::new();
    let first = ls.advance_to(10, &mut |state| {
        ls_samples.push(state.tick);
        vec![slot_input(1, 0, 0)]
    });
    assert_eq!(first.ran, 1);
    assert!(!first.stalled);
    assert_eq!(ls.current_tick(), 1);
    assert_eq!(ls.confirmed(), Some(0));
    assert_eq!(ls_samples, vec![0]);

    // Without remote tick 1, lockstep stalls.
    let stalled = ls.advance_to(10, &mut |state| {
        ls_samples.push(state.tick);
        vec![slot_input(1, 0, 0)]
    });
    assert_eq!(stalled.ran, 0);
    assert!(stalled.stalled);
    assert_eq!(ls_samples, vec![0]);

    // As each remote tick arrives, advance_to runs one tick per call (P + 1 = 1).
    for t in 1..=3u32 {
        ls.add_input(1, t, slot_input(0, -1, 0)).unwrap();
        let step = ls.advance_to(10, &mut |state| {
            ls_samples.push(state.tick);
            vec![slot_input(1, 0, 0)]
        });
        assert_eq!(step.ran, 1);
        assert_eq!(step.reran, 0);
        assert!(!step.stalled);
        assert!(step.ran + step.reran <= 1);
        assert_eq!(ls.confirmed(), Some(t));
    }
    assert_eq!(ls_samples, vec![0, 1, 2, 3]);

    // D = 0, P = 3 with silent slot 1: runs exactly P = 3 speculative ticks (0, 1, 2) past None, then stalls.
    let zero_delay = two_player_start(0, 3);
    let mut zd = Timeline::<ProbeGame>::new(&zero_delay, 0b0001).unwrap();
    let zd_step = zd.advance_to(10, &mut |_| vec![slot_input(1, 0, 0)]);
    assert_eq!(zd_step.ran, 3);
    assert!(zd_step.stalled);
    assert_eq!(zd.current_tick(), 3);
    assert_eq!(zd.confirmed(), None);

    // TooFarAhead check: tick > current + P + 64 is rejected.
    let too_far = ls.current_tick() + 65;
    assert!(matches!(
        ls.add_input(1, too_far, SlotInput::default()),
        Err(NetError::TooFarAhead { .. })
    ));

    // All-absent roster after tick 1 advances cleanly without hanging.
    let mut all_dropped = Roster::start(PeerId(1), &[(PeerId(1), 1)]).unwrap();
    all_dropped.set_present(0, 1, false).unwrap();
    let mut dropped_start = two_player_start(1, 4);
    dropped_start.roster = all_dropped;
    let mut dropped_tl = Timeline::<ProbeGame>::new(&dropped_start, 0b0001).unwrap();
    let adv_dropped = dropped_tl.advance_to(3, &mut |_| vec![slot_input(1, 0, buttons::ACTION)]);
    assert_eq!(adv_dropped.ran, 3);
    assert!(!adv_dropped.stalled);
    assert_eq!(dropped_tl.confirmed(), Some(2));

    // Inputs sent for a slot while it is absent do not pollute its prediction once it becomes present later.
    let mut late_join_roster = Roster::start(PeerId(1), &[(PeerId(1), 1)]).unwrap();
    late_join_roster.slots[1] = Some(PeerId(2));
    late_join_roster.set_present(1, 3, true).unwrap();
    let mut lj_start = two_player_start(1, 4);
    lj_start.roster = late_join_roster;
    let mut lj_tl = Timeline::<ProbeGame>::new(&lj_start, 0b0001).unwrap();
    lj_tl
        .add_input(1, 1, slot_input(1, 1, buttons::ACTION))
        .unwrap();
    // Advance through tick 3 (slot 1 joins at tick 3 with no known input yet -> predicts idle, not (1, 1)).
    lj_tl.advance_to(4, &mut |_| vec![SlotInput::default()]);
    let mut plain_lj = Session::<ProbeGame>::new(7u32, 99, 8).unwrap();
    for t in 0..4u32 {
        let mask = if t < 3 { 0b0001 } else { 0b0011 };
        let (m, c) = merge(&[SlotInput::default(); 4], mask);
        let (prep, _) = prepare_inputs::<ProbeGame>(plain_lj.state(), &m, &c);
        plain_lj.step(&prep);
    }
    assert_eq!(lj_tl.state(), plain_lj.state());
}
