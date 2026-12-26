//! `Inputs::crank` and its helpers: recorded in whole numbers, absent from old recordings, and the same on replay.

use game::crank::{Crank, Notches};
use game::replay::{load_game_replay, verify};
use game::session::Session;
use game::{ConfigError, Fx, Game, Inputs, Shell, StateHasher, TickCtx};

/// A reel: the crank lets line out by notches, and the direction buttons do the same without one.
struct Reel;

#[derive(Clone, serde::Serialize)]
struct Reeling {
    notches: Notches,
    line: i32,
    last: Crank,
}

impl Game for Reel {
    type Config = ();
    type State = Reeling;
    const NAME: &'static str = "reel";
    const TICK_RATE: u32 = 30;
    const CRANK: bool = true;
    fn init(_: &(), _: u32) -> Result<Reeling, ConfigError> {
        Ok(Reeling {
            notches: Notches::new(12),
            line: 0,
            last: Crank::default(),
        })
    }
    fn tick(state: &mut Reeling, inputs: &Inputs, _: &mut TickCtx) {
        state.line += state.notches.step(inputs.crank) + i32::from(inputs.players[0].axis[0]);
        state.last = inputs.crank.unwrap_or(state.last);
    }
    fn hash(state: &Reeling, h: &mut StateHasher) {
        h.write(&(state.notches, state.last));
        h.write(&state.line);
    }
}

fn cranked(angle: u16, change: i16) -> Inputs {
    Inputs {
        crank: Some(Crank {
            angle,
            change,
            docked: false,
        }),
        ..Inputs::default()
    }
}

#[test]
fn the_crank_is_left_out_when_absent_and_reads_back_exactly() {
    let idle = serde_json::to_string(&Inputs::default()).unwrap();
    assert!(!idle.contains("crank"), "{idle}");
    let full = cranked(35999, i16::MIN);
    let text = serde_json::to_string(&full).unwrap();
    let crank = r#""crank":{"angle":35999,"change":-32768,"docked":false}}"#;
    assert!(text.ends_with(crank), "{text}");
    assert_eq!(serde_json::from_str::<Inputs>(&text).unwrap(), full);
    assert_eq!(full.clamped(), full);
    assert!(serde_json::from_str::<Inputs>(r#"{"players":[{}],"crank":{"speed":1}}"#).is_err());
}

#[test]
fn a_recorded_crank_has_one_form() {
    assert_eq!(cranked(36000, 5).clamped(), cranked(0, 5));
    assert_eq!(cranked(65535, -5).clamped(), cranked(29535, -5));
    let docked = Crank {
        angle: 900,
        change: 44,
        docked: true,
    };
    let inputs = Inputs {
        crank: Some(docked),
        ..Inputs::default()
    };
    let recorded = inputs.clamped().crank.unwrap();
    assert_eq!(
        (recorded.angle, recorded.change, recorded.docked),
        (900, 0, true)
    );
}

#[test]
fn the_handle_points_up_then_right_then_down() {
    let at = |angle| Crank {
        angle,
        ..Crank::default()
    };
    let one = Fx::ONE.raw();
    for (angle, way) in [
        (0, [0, one]),
        (9000, [one, 0]),
        (18000, [0, -one]),
        (27000, [-one, 0]),
    ] {
        let to = at(angle).direction();
        let off = [(to.x.raw() - way[0]).abs(), (to.y.raw() - way[1]).abs()];
        assert!(off.iter().all(|v| *v <= 2), "{angle}: {to:?}");
    }
    assert_eq!(at(4550).degrees(), Fx::ratio(91, 2));
    let back = Crank {
        change: -150,
        ..Crank::default()
    };
    assert_eq!(back.turned(), Fx::ratio(-3, 2));
}

#[test]
fn notches_count_whole_clicks_and_keep_the_rest() {
    let crank = |change| cranked(0, change).crank;
    let mut notches = Notches::new(12);
    let told: Vec<i32> = [2900, 100, 6500, -400, -100, -3100, -3000]
        .map(|change| notches.step(crank(change)))
        .into();
    // 30 degrees a notch. Turning back over an edge only just passed does not click again until a whole notch back.
    assert_eq!(told, [0, 1, 2, 0, 0, -1, -1]);
    assert_eq!(notches.step(None), 0);
    // Small steps add up to exactly the same count, whichever way they are cut.
    let mut fine = Notches::new(360);
    let clicks: i32 = (0..36000).map(|_| fine.step(crank(1))).sum();
    assert_eq!(clicks, 360);
    // The ends of the range do not overflow.
    let mut most = Notches::new(u16::MAX);
    assert_eq!(most.step(crank(i16::MAX)), 327);
    assert_eq!(Notches::new(0), Notches::new(1));
}

#[test]
fn a_cranked_session_replays_to_the_same_hashes() {
    let mut session = Session::<Reel>::new((), 3, 30).unwrap();
    let mut angle = 0_i32;
    for t in 0..200_i32 {
        let change = (t % 37 - 12) * 210;
        angle = (angle + change).rem_euclid(36000);
        session.step(&cranked(angle as u16, change as i16));
    }
    assert!(session.state().line != 0);
    let text = serde_json::to_string(&session.record()).unwrap();
    let replay = load_game_replay(&text).unwrap();
    assert_eq!(verify::<Reel>(&replay).unwrap(), None);
    session.seek(57).unwrap();
    assert_eq!(session.hash().to_hex(), replay.hashes[56]);
}

#[test]
fn games_do_not_ask_for_a_crank_unless_they_say_so() {
    struct Plain;
    impl Game for Plain {
        type Config = ();
        type State = ();
        const NAME: &'static str = "plain";
        const TICK_RATE: u32 = 60;
        fn init(_: &(), _: u32) -> Result<(), ConfigError> {
            Ok(())
        }
        fn tick(_: &mut (), _: &Inputs, _: &mut TickCtx) {}
        fn hash(_: &(), _: &mut StateHasher) {}
    }
    let asks = [Plain::CRANK, Reel::CRANK, Shell::<Reel>::CRANK];
    assert_eq!(asks, [false, true, true]);
}
