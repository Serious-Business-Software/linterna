//! A game played with adjusted touch controls records ordinary key presses, so its replay is the one a player with the
//! default controls makes; and a replay is watched with the default ones. The adjusting
//! screen keeps the phone's motion from the game as it keeps the keys (TC-9).

use game::platform::TouchMode;
use game::session::Session;
use game::touch_controls::{TouchControl, TouchLayout};
use game::{ConfigError, Game, Inputs, Screen, Space, StateHasher, TickCtx};
use render::present::Camera;
use runtime::bindings::ActionMap;
use runtime::input::{
    MotionReading, MotionSampler, RunnerInput, TouchDesk, TouchPhase, TouchPointer, TouchStore,
    encode_touch_layout, import_legacy,
};

/// Adds up what player one does.
struct Tally;

impl Game for Tally {
    type Config = ();
    type State = [i32; 3];
    const NAME: &'static str = "Tally";
    const TICK_RATE: u32 = 60;
    const TOUCH: TouchMode = TouchMode::DualControls;
    const TOUCH_ADJUST: bool = true;
    fn init(_: &(), _: u32) -> Result<[i32; 3], ConfigError> {
        Ok([0; 3])
    }
    fn tick(state: &mut [i32; 3], inputs: &Inputs, _: &mut TickCtx) {
        let player = &inputs.players[0];
        state[0] += i32::from(player.axis[0]);
        state[1] += i32::from(player.axis[1]);
        state[2] += player.buttons as i32;
    }
    fn hash(state: &[i32; 3], h: &mut StateHasher) {
        state.iter().for_each(|v| h.write_i32(*v));
    }
}

/// `Tally` on a portrait screen.
struct Tall;

impl Game for Tall {
    type Config = ();
    type State = ();
    const NAME: &'static str = "Tall";
    const TICK_RATE: u32 = 60;
    const SCREEN: Screen = Screen::PORTRAIT;
    fn init(_: &(), _: u32) -> Result<(), ConfigError> {
        Ok(())
    }
    fn tick(_: &mut (), _: &Inputs, _: &mut TickCtx) {}
    fn hash(_: &(), _: &mut StateHasher) {}
}

/// Always holds the swapped layout.
struct Swapped;

impl TouchStore for Swapped {
    fn load(&self) -> Result<Option<String>, String> {
        let mut layout = TouchLayout::default();
        layout.swapped = true;
        Ok(Some(encode_touch_layout(&layout)))
    }
    fn save(&mut self, _: &str) -> Result<(), String> {
        Ok(())
    }
}

/// Plays a second of `Tally`: the pad's right arrow, then Action with it. `x` places a finger by its distance from
/// the left edge under the default layout.
fn play(mut desk: TouchDesk, x: impl Fn(f32) -> f32) -> Session<Tally> {
    let map = import_legacy(&ActionMap::default()).expect("the default keys");
    let mut input = RunnerInput::new(map, [1280, 720]);
    let camera = Camera::follow(fixed::WorldPos::default(), 10.0, 16.0 / 9.0);
    let mut session = Session::<Tally>::new((), 1, 60).expect("no config to refuse");
    for tick in 0..60 {
        match tick {
            // The arrow is right of the pad's centre wherever the pad is.
            5 => drop(desk.contact(1, TouchPhase::Start, [x(90.) + 60., 544.])),
            20 => drop(desk.contact(2, TouchPhase::Start, [x(1192.), 610.])),
            30 => drop(desk.contact(1, TouchPhase::End, [x(90.) + 60., 544.])),
            40 => drop(desk.contact(2, TouchPhase::End, [x(1192.), 610.])),
            _ => {}
        }
        let mut keys = Vec::new();
        desk.drain(&mut keys);
        keys.into_iter().for_each(|key| input.push_device(key));
        input.begin_frame();
        session.step(&input.take_tick_inputs(&camera, Space::World));
    }
    session
}

#[test]
fn a_swapped_player_makes_the_same_recording() {
    let default = play(TouchDesk::for_game::<Tally>(true, None), |x| x);
    let swapped = TouchDesk::for_game::<Tally>(true, Some(Box::new(Swapped)));
    let swapped = play(swapped, |x| 1280. - x);
    assert_eq!(default.state()[0], 25, "the arrow was held for 25 ticks");
    assert_ne!(default.state()[2], 0, "the button was pressed");
    let replay = swapped.record();
    assert_eq!(replay.inputs, default.record().inputs);
    assert_eq!(replay.hashes, default.record().hashes);
    assert_eq!(
        game::replay::verify::<Tally>(&replay).expect("it runs"),
        None
    );
}

#[test]
fn a_replay_ignores_the_saved_layout() {
    let swapped = |live| {
        let desk = TouchDesk::for_game::<Tally>(live, Some(Box::new(Swapped)));
        desk.controls().expect("a pad").swapped
    };
    assert!(swapped(true));
    assert!(!swapped(false));
}

#[test]
fn the_controls_start_on_the_games_own_screen() {
    let desk = TouchDesk::for_game::<Tall>(true, None);
    let controls = desk.controls().expect("a pad");
    let stick = controls.spot(TouchControl::Stick).expect("a stick");
    assert_eq!(stick.at, [180, 1120]);
}

/// One frame of a runner with a phone's sensor, in the runner's order: whether the adjusting screen holds the game off,
/// the sensor, and then a tick with the motion and the fingers it gets, if there is one.
fn frame(
    desk: &mut TouchDesk,
    pointer: &mut TouchPointer,
    motion: &mut MotionSampler,
    degrees: f32,
) -> Option<Inputs> {
    desk.advance(1_000_000_000 / 60);
    let held_off = desk.holds_off();
    motion.read(MotionReading {
        down: [0., 0., -1.],
        turned: [degrees, 0., 0.],
        push: degrees,
        seconds: 1. / 60.,
    });
    if held_off {
        motion.drop_turning();
        pointer.release_all();
        pointer.drop_fingers();
        return None;
    }
    Some(Inputs {
        motion: motion.take(),
        fingers: pointer.take_fingers(false, |px| px.map(|v| v as i16)),
        ..Inputs::default()
    })
}

#[test]
fn turning_the_phone_while_adjusting_never_reaches_the_game() {
    let mut desk = TouchDesk::for_game::<Tally>(true, None);
    let (mut pointer, mut motion) = (TouchPointer::default(), MotionSampler::default());
    desk.show();
    let mut next = |desk: &mut TouchDesk, degrees| frame(desk, &mut pointer, &mut motion, degrees);
    let turned = |inputs: Option<Inputs>| inputs.expect("a tick").motion.expect("a sensor").turned;
    assert_eq!(turned(next(&mut desk, 2.)), [200, 0, 0]);
    desk.request();
    for _ in 0..30 {
        assert!(next(&mut desk, 3.).is_none(), "no tick while it is open");
    }
    desk.contact(1, TouchPhase::Start, [640., 508.]);
    desk.contact(1, TouchPhase::End, [640., 508.]);
    assert!(!desk.is_adjusting(), "Done was tapped");
    assert!(next(&mut desk, 3.).is_none(), "nor in the frame after");
    let first = next(&mut desk, 1.).expect("a tick");
    assert_eq!(first.fingers, [None; 5]);
    let felt = first.motion.expect("a sensor");
    assert_eq!((felt.turned, felt.push), ([100, 0, 0], 16));
    assert_eq!(felt.down, [0, 0, -64], "how it is held is known at once");
}
