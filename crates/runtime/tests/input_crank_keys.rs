//! The desktop stand-in for a crank: the wheel and two keys, as recorded cranks.

use game::Crank;
use runtime::input::{CrankKeys, DeviceEvent, HostEvent, KeyCode};

const FRAME: f32 = 1.0 / 60.0;

fn device(event: DeviceEvent) -> HostEvent {
    HostEvent::Device(event)
}

fn crank(angle: u16, change: i16) -> Crank {
    Crank {
        angle,
        change,
        docked: false,
    }
}

#[test]
fn the_wheel_turns_it_and_the_first_tick_gets_all_of_it() {
    let mut keys = CrankKeys::default();
    assert_eq!(keys.take(), crank(0, 0));
    let wheel = |lines| [device(DeviceEvent::WheelLines(lines))];
    keys.frame(&wheel(2.0), FRAME, false);
    keys.frame(&wheel(1.0), FRAME, false);
    assert_eq!(keys.take(), crank(4500, 4500));
    assert_eq!(keys.take(), crank(4500, 0));
    keys.frame(&wheel(-4.0), FRAME, false);
    assert_eq!(keys.take(), crank(34500, -6000));
    keys.frame(&[device(DeviceEvent::WheelPixels(10.0))], FRAME, false);
    assert_eq!(keys.take(), crank(34800, 300));
}

#[test]
fn a_held_key_turns_half_a_turn_a_second_whatever_the_frame_rate() {
    for frames in [30_u16, 60, 144] {
        let mut keys = CrankKeys::default();
        keys.frame(
            &[device(DeviceEvent::Key(KeyCode::BracketRight, true))],
            0.0,
            false,
        );
        let mut turned = 0;
        for _ in 0..frames {
            keys.frame(&[], 1.0 / f32::from(frames), false);
            turned += i32::from(keys.take().change);
        }
        assert!(
            (17998..=18002).contains(&turned),
            "{frames} a second: {turned}"
        );
        keys.frame(
            &[device(DeviceEvent::Key(KeyCode::BracketRight, false))],
            FRAME,
            false,
        );
        keys.take();
        keys.frame(&[], 1.0, false);
        assert_eq!(keys.take().change, 0);
    }
}

#[test]
fn nothing_turns_while_the_game_takes_no_input() {
    let mut keys = CrankKeys::default();
    let down = [
        device(DeviceEvent::Key(KeyCode::BracketLeft, true)),
        device(DeviceEvent::WheelLines(3.0)),
    ];
    keys.frame(&down, FRAME, false);
    keys.frame(&down, FRAME, true);
    assert_eq!(keys.take(), crank(0, 0));
    keys.frame(&[], 1.0, false);
    assert_eq!(keys.take(), crank(0, 0));
    keys.frame(&down[..1], 0.5, false);
    assert_eq!(keys.take(), crank(27000, -9000));
    keys.frame(&[device(DeviceEvent::Focus(false))], 1.0, false);
    assert_eq!(keys.take(), crank(27000, 0));
}

#[test]
fn a_wild_wheel_stays_in_range() {
    let mut keys = CrankKeys::default();
    keys.frame(&[device(DeviceEvent::WheelLines(1.0e9))], FRAME, false);
    assert_eq!(keys.take(), crank(32767, i16::MAX));
    keys.frame(&[device(DeviceEvent::WheelLines(f32::NAN))], FRAME, false);
    assert_eq!(keys.take(), crank(32767, 0));
}
