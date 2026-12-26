//! `Inputs::face` and its helpers: recorded like motion, absent from old recordings, and the same on every machine.

use game::face::{Blink, Blinks, Eyes, Face, GazeAim};
use game::replay::{load_game_replay, verify};
use game::session::Session;
use game::{ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, View, WorldPos};

/// Calibrates on nine places, then keeps where the player looks.
struct Looker;

#[derive(Clone, Default, serde::Serialize)]
struct Looking {
    aim: GazeAim,
    blinks: Blinks,
    at: [i16; 2],
    winks: u32,
}

impl Game for Looker {
    type Config = ();
    type State = Looking;
    const NAME: &'static str = "looker";
    const TICK_RATE: u32 = 60;
    const FACE: bool = true;
    fn init(_: &(), _: u32) -> Result<Looking, ConfigError> {
        Ok(Looking::default())
    }
    fn tick(state: &mut Looking, inputs: &Inputs, ctx: &mut TickCtx) {
        if let Some(blink) = state.blinks.step(inputs.face) {
            state.winks += u32::from(blink.eyes != Eyes::Both);
        }
        let Some(face) = inputs.face else { return };
        match PLACES.get(ctx.tick() as usize / 10) {
            Some(place) => state.aim.add(face, *place),
            None => state.at = state.aim.point(face).unwrap_or_default(),
        }
    }
    fn hash(state: &Looking, h: &mut StateHasher) {
        h.write(&(state.aim, state.blinks));
        h.write(&(state.at, state.winks));
    }
    fn draw(_: &Looking, _: &mut DrawList) {}
    fn view(_: &Looking) -> View {
        View {
            center: WorldPos::default(),
            half_height: game::Fx::from_int(10),
        }
    }
}

const PLACES: [[i16; 2]; 9] = [
    [360, 640],
    [80, 120],
    [640, 120],
    [80, 1160],
    [640, 1160],
    [360, 120],
    [360, 1160],
    [80, 640],
    [640, 640],
];

/// The raw gaze of a player looking at a place: squeezed, sheared and off to one side, as a real one is.
fn looking_at([x, y]: [i16; 2]) -> Face {
    let (x, y) = (i32::from(x), i32::from(y));
    Face {
        gaze: [
            ((x - 360) * 7 / 10 + y / 20 + 90) as i16,
            (-y * 8 / 10 + x / 30 - 45) as i16,
        ],
        ..Face::default()
    }
}

fn eyes(left: u8, right: u8) -> Option<Face> {
    Some(Face {
        closed: [left, right],
        ..Face::default()
    })
}

fn calibrated(places: &[[i16; 2]]) -> GazeAim {
    let mut aim = GazeAim::default();
    for place in places {
        (0..30).for_each(|_| aim.add(looking_at(*place), *place));
    }
    aim
}

#[test]
fn face_is_left_out_when_absent_and_reads_back_exactly() {
    let idle = serde_json::to_string(&Inputs::default()).unwrap();
    assert!(!idle.contains("face"), "{idle}");
    let full = Inputs {
        face: Some(Face {
            gaze: [i16::MIN, 5],
            closed: [0, 100],
            head: [-300, 0, 1800],
        }),
        ..Inputs::default()
    };
    assert_eq!(full.clamped(), full);
    let text = serde_json::to_string(&full).unwrap();
    let face = r#""face":{"gaze":[-32768,5],"closed":[0,100],"head":[-300,0,1800]}}"#;
    assert!(text.ends_with(face), "{text}");
    assert_eq!(serde_json::from_str::<Inputs>(&text).unwrap(), full);
    assert!(serde_json::from_str::<Inputs>(r#"{"players":[{}],"face":{"nose":1}}"#).is_err());
}

#[test]
fn calibrating_undoes_a_squeezed_and_shifted_gaze() {
    let aim = calibrated(&PLACES);
    for place in [[200, 300], [500, 900], [360, 1000], [80, 120]] {
        let [x, y] = aim.point(looking_at(place)).unwrap();
        let off = [x - place[0], y - place[1]];
        assert!(
            off.iter().all(|v| v.abs() <= 4),
            "{place:?} is off by {off:?}"
        );
    }
}

#[test]
fn looks_at_one_place_or_along_one_line_do_not_calibrate() {
    assert!(!GazeAim::default().ready());
    assert!(!calibrated(&PLACES[..1]).ready());
    assert!(!calibrated(&[[80, 640], [360, 640], [640, 640]]).ready());
    assert!(!calibrated(&[[80, 120], [360, 640], [640, 1160]]).ready());
    assert!(calibrated(&PLACES[..4]).ready());
}

#[test]
fn the_largest_gaze_and_the_most_samples_stay_in_range() {
    let ends = [i16::MIN, i16::MAX];
    let mut aim = GazeAim::default();
    for i in 0..GazeAim::MOST as usize + 100 {
        let at = [ends[i % 2], ends[i / 2 % 2]];
        aim.add(
            Face {
                gaze: at,
                ..Face::default()
            },
            at,
        );
    }
    for x in ends {
        for y in ends {
            let face = Face {
                gaze: [x, y],
                ..Face::default()
            };
            assert_eq!(aim.point(face), Some([x, y]));
        }
    }
}

#[test]
fn blinks_and_winks_are_told_apart_when_the_eyes_open() {
    let play = |ticks: &[(u8, u8)]| {
        let mut blinks = Blinks::default();
        let told = ticks.iter().map(|(l, r)| blinks.step(eyes(*l, *r)));
        told.flatten().collect::<Vec<_>>()
    };
    let told = |eyes, ticks| vec![Blink { eyes, ticks }];
    assert_eq!(play(&[(5, 5), (30, 35), (55, 50), (10, 10)]), []);
    // One eye is a tick behind the other in a plain blink.
    assert_eq!(
        play(&[(70, 50), (90, 90), (90, 90), (50, 70), (5, 5), (5, 5)]),
        told(Eyes::Both, 4)
    );
    // The other eye half closes in a wink.
    assert_eq!(
        play(&[(80, 45), (95, 55), (90, 50), (10, 5)]),
        told(Eyes::Left, 3)
    );
    assert_eq!(play(&[(20, 80), (30, 95), (5, 10)]), told(Eyes::Right, 2));

    let mut blinks = Blinks::default();
    blinks.step(eyes(90, 90));
    assert_eq!(blinks.closed_ticks(), 1);
    assert_eq!(blinks.step(None), None);
    assert_eq!(blinks.step(eyes(0, 0)), None, "a lost face is not a blink");
}

#[test]
fn a_run_with_a_face_verifies_seeks_and_replays() {
    let mut session = Session::<Looker>::new((), 1, 60).unwrap();
    for tick in 0..240_usize {
        let place = PLACES.get(tick / 10).copied().unwrap_or([500, 900]);
        let mut face = looking_at(place);
        if (150..170).contains(&tick) {
            face.closed = [95, 30];
        }
        session.step(&Inputs {
            face: (tick % 50 != 49).then_some(face),
            ..Inputs::default()
        });
    }
    assert_eq!(session.state().winks, 1);
    assert!((session.state().at[1] - 900).abs() <= 4);
    let end = session.hash();
    let replay = load_game_replay(&serde_json::to_string(&session.record()).unwrap()).unwrap();
    assert_eq!(verify::<Looker>(&replay).unwrap(), None);
    session.seek(60).unwrap();
    session.seek(240).unwrap();
    assert_eq!(session.hash(), end);
}
