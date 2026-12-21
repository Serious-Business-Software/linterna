//! A `Signal` is a host's answer to a game: at most one a tick, recorded in `Inputs`, so a replay hears exactly what
//! the live session heard. A request goes the other way, as an event whose kind starts with `ask.`.

use game::session::Session;
use game::{
    ConfigError, DrawList, Event, Game, Inputs, Signal, SignalKind, StateHasher, TickCtx, View,
};
use serde_json::json;

const SCORE: SignalKind = SignalKind::once("test.score");

fn signal(id: u32, value: i64) -> Inputs {
    Inputs {
        signal: Some(Signal {
            kind: SCORE,
            id,
            value,
        }),
        ..Inputs::default()
    }
}

/// Adds up the scores it is told and asks for another after each.
struct Listener;

#[derive(Clone, serde::Serialize)]
struct Heard {
    total: i64,
}

impl Game for Listener {
    type Config = ();
    type State = Heard;
    const NAME: &'static str = "listener";
    const TICK_RATE: u32 = 60;

    fn init(_: &(), _: u32) -> Result<Heard, ConfigError> {
        Ok(Heard { total: 0 })
    }

    fn tick(state: &mut Heard, inputs: &Inputs, ctx: &mut TickCtx) {
        if let Some(Signal {
            kind: SCORE,
            id,
            value,
        }) = inputs.signal
        {
            state.total += value;
            ctx.ask("ask.test.more", id, 1);
        }
    }

    fn hash(state: &Heard, h: &mut StateHasher) {
        h.write_u32(state.total as u32);
    }

    fn draw(_: &Heard, _: &mut DrawList) {}

    fn view(_: &Heard) -> View {
        View {
            center: fixed::WorldPos::default(),
            half_height: fixed::Fx::from_int(9),
        }
    }
}

#[test]
fn inputs_without_a_signal_read_and_write_as_before() {
    let idle = serde_json::to_value(Inputs::default()).unwrap();
    assert_eq!(
        idle.as_object().unwrap().keys().collect::<Vec<_>>(),
        ["players"]
    );
    let old: Inputs = serde_json::from_value(json!({"players": [{}]})).unwrap();
    assert_eq!(old.signal, None);
}

#[test]
fn a_signal_round_trips_and_refuses_unknown_fields() {
    let inputs = signal(3, -5_000_000_000);
    let written = serde_json::to_value(inputs).unwrap();
    assert_eq!(
        written["signal"],
        json!({"kind": SCORE, "id": 3, "value": -5_000_000_000_i64})
    );
    assert_eq!(serde_json::from_value::<Inputs>(written).unwrap(), inputs);
    let odd = json!({"players": [{}], "signal": {"kind": 1, "id": 0, "value": 0, "text": "Ann"}});
    assert!(serde_json::from_value::<Inputs>(odd).is_err());
}

#[test]
fn clamping_keeps_the_signal() {
    assert_eq!(signal(1, 2).clamped().signal, signal(1, 2).signal);
}

#[test]
fn a_kind_is_a_fixed_number_for_its_name() {
    // FNV-1a with the top two bits replaced: part of the replay format, so these numbers must never change.
    assert_eq!(SignalKind::once("a"), SignalKind(0x240C_292C));
    assert_eq!(SignalKind::state("a"), SignalKind(0x640C_292C));
    assert_eq!(SignalKind::status("a"), SignalKind(0xA40C_292C));
    assert_ne!(SignalKind::once("a"), SignalKind::once("b"));
}

#[test]
fn a_kind_says_whether_it_keeps_its_last_value() {
    let [once, state, status] = [
        SignalKind::once("a"),
        SignalKind::state("a"),
        SignalKind::status("a"),
    ];
    assert_eq!(
        [once, state, status].map(SignalKind::is_state),
        [false, true, true]
    );
    assert_eq!(
        [once, state, status].map(SignalKind::is_status),
        [false, false, true]
    );
}

#[test]
fn a_session_records_signals_and_its_replay_hears_them_again() {
    let mut live = Session::<Listener>::new((), 7, 4).unwrap();
    let mut hashes = Vec::new();
    for inputs in [Inputs::default(), signal(1, 40), signal(2, 2)] {
        hashes.push(live.step(&inputs));
    }
    assert_eq!(live.state().total, 42);
    assert_eq!(
        live.events(),
        [Event {
            kind: "ask.test.more",
            id: 2,
            value: 1
        }]
    );

    let replay = live.record();
    let mut again = Session::<Listener>::new((), 7, 4).unwrap();
    let replayed: Vec<_> = replay.inputs.iter().map(|i| again.step(i)).collect();
    assert_eq!(replayed, hashes);
}

#[test]
#[should_panic(expected = "ask.")]
fn a_request_must_be_named_as_one() {
    TickCtx::new(0, 0).ask("test.more", 0, 0);
}
