//! The phone sample, played from recorded inputs: with the motion sensors, without them, and with several fingers.

use linterna::game::replay::GameReplay;
use linterna::prelude::*;
use samples::phone::{CENTER, HAPTICS, Phone, PhoneConfig, haptic_button};

fn session() -> Session<Phone> {
    Session::<Phone>::new(PhoneConfig::default(), 1, 60).unwrap()
}

fn held(down: [i8; 3]) -> Inputs {
    Inputs {
        motion: Some(Motion {
            down,
            ..Motion::default()
        }),
        ..Inputs::default()
    }
}

fn press(id: WidgetId) -> Inputs {
    Inputs {
        ui: Some(UiAction::Activate(id)),
        ..Inputs::default()
    }
}

fn steps(session: &mut Session<Phone>, inputs: Inputs, ticks: u32) {
    (0..ticks).for_each(|_| _ = session.step(&inputs));
}

/// Every word on the screen's labels and buttons.
fn words(session: &Session<Phone>) -> String {
    UiTree::of::<Phone>(session.state()).describe()
}

const LEANED_BACK: [i8; 3] = [0, -45, -45];

#[test]
fn tilting_rolls_the_ball_and_centring_takes_the_new_hold_as_the_middle() {
    let mut s = session();
    steps(&mut s, held(LEANED_BACK), 30);
    let start = s.state().ball();
    assert_eq!(
        start,
        session().state().ball(),
        "the first hold is the middle"
    );

    let right_side_down = [30, -40, -40];
    steps(&mut s, held(right_side_down), 30);
    let rolled = s.state().ball();
    assert!(rolled[0] > start[0], "right side down rolls right");
    let mut top_away = s.clone();
    steps(&mut top_away, held([0, -20, -60]), 60);
    assert!(
        top_away.state().ball()[1] < rolled[1],
        "top away rolls up the screen"
    );

    s.step(&Inputs {
        ui: Some(UiAction::Activate(CENTER)),
        ..held(right_side_down)
    });
    steps(&mut s, held(right_side_down), 120);
    let rest = s.state().ball();
    steps(&mut s, held(right_side_down), 30);
    assert_eq!(s.state().ball(), rest, "held the same way, it stays");
}

#[test]
fn without_a_sensor_the_keys_and_a_finger_steer() {
    let start = session().state().ball();
    let mut keys = session();
    let mut inputs = Inputs::default();
    inputs.players[0].axis = [-1, 1];
    steps(&mut keys, inputs, 30);
    assert!(keys.state().ball()[0] < start[0] && keys.state().ball()[1] < start[1]);

    let mut finger = session();
    let mut inputs = Inputs::default();
    inputs.fingers[2] = Some(Finger { pos: [1000, 400] });
    steps(&mut finger, inputs, 240);
    let [x, y] = finger.state().ball();
    assert!((x - 1000).abs() < 12 && (y - 400).abs() < 12, "{x} {y}");
    assert!(words(&finger).contains("No motion sensor"));
}

#[test]
fn a_finger_does_not_steer_a_phone_that_tilts() {
    let mut s = session();
    let mut inputs = held(LEANED_BACK);
    inputs.fingers[0] = Some(Finger { pos: [1000, 400] });
    steps(&mut s, inputs, 60);
    assert_eq!(s.state().ball(), session().state().ball());
}

#[test]
fn rolling_onto_the_star_scores_and_moves_it() {
    let mut s = session();
    let star = s.state().star;
    let mut inputs = Inputs::default();
    inputs.fingers[0] = Some(Finger { pos: star });
    for _ in 0..600 {
        s.step(&inputs);
        if s.state().stars > 0 {
            break;
        }
    }
    assert_eq!(s.state().stars, 1);
    assert_ne!(s.state().star, star);
}

#[test]
fn each_of_the_nine_haptics_has_a_labelled_button() {
    let mut s = session();
    let said = words(&s);
    for (i, (haptic, label)) in HAPTICS.into_iter().enumerate() {
        assert!(said.contains(label), "{label}");
        s.step(&press(haptic_button(i)));
        assert_eq!(s.ui_rejection(), None);
        assert_eq!(Haptic::of_tick(s.events()), Some(haptic));
        s.step(&Inputs::default());
        assert_eq!(Haptic::of_tick(s.events()), None, "once for each press");
    }
}

#[test]
fn the_raw_numbers_are_on_the_screen() {
    let mut s = session();
    let motion = Motion {
        down: [11, -52, -33],
        turned: [150, -1250, 7],
        push: 19,
    };
    let inputs = Inputs {
        motion: Some(motion),
        ..Inputs::default()
    };
    steps(&mut s, inputs, 4);
    let said = words(&s);
    for number in ["11, -52, -33", "150, -1250, 7", "Push 19", "6, -50, 0"] {
        assert!(said.contains(number), "{number} is not in {said}");
    }
}

#[test]
fn a_recording_with_motion_and_fingers_plays_back_the_same() {
    let mut s = session();
    for tick in 0..200i16 {
        let mut inputs = held([(tick % 50) as i8 - 25, -45, -45]);
        inputs.motion.as_mut().unwrap().push = (tick % 70) as u8;
        for place in 0..(tick / 40) as usize {
            inputs.fingers[place] = Some(Finger {
                pos: [tick * 5, 200],
            });
        }
        s.step(&inputs);
    }
    let json = serde_json::to_string(&s.record()).unwrap();
    let replay: GameReplay = serde_json::from_str(&json).unwrap();
    let mut again = Session::<Phone>::from_replay(&replay, 60).unwrap();
    replay.inputs.iter().for_each(|i| _ = again.step(i));
    assert_eq!(again.hash(), s.hash());
}

#[test]
fn the_package_can_go_on_a_phone() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml");
    let manifest = std::fs::read_to_string(path).unwrap();
    let linterna = manifest
        .split("[package.metadata.linterna]")
        .nth(1)
        .expect("the package has the table");
    let table = linterna.split("\n[").next().unwrap();
    assert!(table.contains("orientation = \"landscape\""), "{table}");
    assert!(table.contains("motion = \""), "{table}");
    assert_eq!(Phone::ORIENTATION, Orientation::Landscape);
    assert_eq!(Phone::TOUCH, TouchMode::Fingers);
    const { assert!(Phone::MOTION) }
}
