//! Motion and fingers as recorded inputs (PH-1): left out of the JSON when empty, recorded exactly, verified, sought,
//! forked and short enough for a moment link, and asked for with `Game::MOTION`.

use game::input::Finger;
use game::moment::{MAX_LINK_CHARS, MomentLink, MomentRun, MomentSource};
use game::motion::Motion;
use game::replay::{load_game_replay, verify};
use game::session::Session;
use game::{ConfigError, Game, Inputs, Shell, StateHasher, TickCtx};
use serde_json::json;

/// Adds up how far the phone turned and where the fingers are.
struct Turner;

impl Game for Turner {
    type Config = ();
    type State = [i32; 3];
    const NAME: &'static str = "turner";
    const TICK_RATE: u32 = 60;
    const MOTION: bool = true;

    fn init(_: &(), _seed: u32) -> Result<[i32; 3], ConfigError> {
        Ok([0; 3])
    }

    fn tick(state: &mut [i32; 3], inputs: &Inputs, _ctx: &mut TickCtx) {
        if let Some(motion) = inputs.motion {
            state[0] += i32::from(motion.turned[2]);
            state[1] += i32::from(motion.down[0]) + i32::from(motion.push);
        }
        for finger in inputs.fingers.iter().flatten() {
            state[2] += i32::from(finger.pos[0]) - i32::from(finger.pos[1]);
        }
    }

    fn hash(state: &[i32; 3], h: &mut StateHasher) {
        for v in state {
            h.write_i32(*v);
        }
    }
}

/// A game that never mentions motion.
struct Plain;

impl Game for Plain {
    type Config = ();
    type State = ();
    const NAME: &'static str = "plain";
    const TICK_RATE: u32 = 60;

    fn init(_: &(), _seed: u32) -> Result<(), ConfigError> {
        Ok(())
    }

    fn tick(_: &mut (), _: &Inputs, _: &mut TickCtx) {}

    fn hash(_: &(), _: &mut StateHasher) {}
}

/// A phone turned back and forth on every tick, with a finger that comes and goes.
fn played(tick: i32) -> Inputs {
    let wave = (tick % 40 - 20).abs() - 10;
    let mut inputs = Inputs {
        motion: Some(Motion {
            down: [wave as i8, -60, -20],
            turned: [
                (wave * 3) as i16,
                (tick * 7 % 11) as i16,
                (wave * 25) as i16,
            ],
            push: (tick % 3) as u8,
        }),
        ..Inputs::default()
    };
    if tick % 50 > 30 {
        inputs.fingers[1] = Some(Finger {
            pos: [(300 + tick) as i16, 500],
        });
    }
    inputs
}

#[test]
fn both_fields_are_left_out_when_empty_and_read_back_exactly() {
    let idle = r#"{"axis":[0,0],"buttons":0}"#;
    let legacy = format!(r#"{{"players":[{idle},{idle},{idle},{idle}]}}"#);
    assert_eq!(serde_json::to_string(&Inputs::default()).unwrap(), legacy);
    let read: Inputs = serde_json::from_str(&legacy).unwrap();
    assert_eq!((read.motion, read.fingers), (None, [None; 5]));

    let full = Inputs {
        motion: Some(Motion {
            down: [0, -64, i8::MIN],
            turned: [-32767, 0, 32767],
            push: 255,
        }),
        fingers: [None, Some(Finger { pos: [-3, 700] }), None, None, None],
        ..Inputs::default()
    };
    assert_eq!(full.clamped(), full);
    let text = serde_json::to_string(&full).unwrap();
    assert!(
        text.ends_with(concat!(
            r#""motion":{"down":[0,-64,-128],"turned":[-32767,0,32767],"push":255},"#,
            r#""fingers":[null,{"pos":[-3,700]},null,null,null]}"#
        )),
        "{text}"
    );
    assert_eq!(serde_json::from_str::<Inputs>(&text).unwrap(), full);
}

#[test]
fn an_unknown_part_of_either_field_is_refused() {
    for bad in [
        json!({"players": [{}], "motion": {"sideways": 1}}),
        json!({"players": [{}], "fingers": [{"pos": [1, 2], "force": 3}, null, null, null, null]}),
        json!({"players": [{}], "fingers": [null]}),
    ] {
        assert!(
            serde_json::from_value::<Inputs>(bad.clone()).is_err(),
            "{bad}"
        );
    }
}

#[test]
fn a_run_with_motion_and_fingers_verifies_seeks_and_forks() {
    let mut session = Session::<Turner>::new((), 1, 30).unwrap();
    for tick in 0..200 {
        session.step(&played(tick));
    }
    let end = session.hash();
    let replay = load_game_replay(&serde_json::to_string(&session.record()).unwrap()).unwrap();
    assert_eq!(replay.inputs[33], played(33));
    assert_eq!(verify::<Turner>(&replay).unwrap(), None);

    session.seek(77).unwrap();
    session.seek(200).unwrap();
    assert_eq!(session.hash(), end);
    session.seek(77).unwrap();
    session.step(&Inputs::default());
    let forked = session.record();
    assert_eq!(forked.inputs.len(), 78);
    assert_eq!(verify::<Turner>(&forked).unwrap(), None);
}

#[test]
fn five_seconds_of_turning_fit_in_a_moment_link() {
    let mut session = Session::<Turner>::new((), 1, 60).unwrap();
    for tick in 0..300 {
        session.step(&played(tick));
    }
    let original = MomentLink {
        tick: 150,
        end: session.hash(),
        source: MomentSource::Run(MomentRun::from_replay(&session.record())),
    };
    let text = original.to_fragment().unwrap();
    assert!(text.len() <= MAX_LINK_CHARS, "{} characters", text.len());
    assert_eq!(MomentLink::parse(&text).unwrap(), original);
}

#[test]
fn a_game_asks_for_motion_and_its_shell_passes_that_on() {
    let asks = [
        Plain::MOTION,
        Shell::<Plain>::MOTION,
        Turner::MOTION,
        Shell::<Turner>::MOTION,
    ];
    assert_eq!(asks, [false, false, true, true]);
}
