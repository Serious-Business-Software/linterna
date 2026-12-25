//! `runtime::input::MotionSampler` (PH-3): a phone's sensor readings as the motion each tick records, and the desktop
//! stand-in that makes readings from the mouse.

use game::motion::{Motion, Tilt};
use runtime::input::{DeviceEvent, KeyCode, MotionReading, MotionSampler, MouseTilt, ScreenTurn};

/// A sixtieth of a second lying still, the way down `down`.
fn still(down: [f32; 3]) -> MotionReading {
    MotionReading {
        down,
        turned: [0.0; 3],
        push: 0.0,
        seconds: 1.0 / 60.0,
    }
}

/// A sixtieth of a second turning `turned` degrees, upright.
fn turning(turned: [f32; 3]) -> MotionReading {
    MotionReading {
        turned,
        ..still([0.0, -1.0, 0.0])
    }
}

fn take(sampler: &mut MotionSampler) -> Motion {
    sampler.take().expect("the sampler has had a reading")
}

#[test]
fn every_screen_turn_gives_the_axes_the_player_sees() {
    // The phone is held with its picture upright; its own axes say which way it was turned to get there.
    for (turn, down, right_side_down, away) in [
        (
            ScreenTurn::None,
            [0.0, -1.0],
            [0.0, 0.0, -2.0],
            [-2.0, 0.0, 0.0],
        ),
        (
            ScreenTurn::Left,
            [-1.0, 0.0],
            [0.0, 0.0, -2.0],
            [0.0, 2.0, 0.0],
        ),
        (
            ScreenTurn::Half,
            [0.0, 1.0],
            [0.0, 0.0, -2.0],
            [2.0, 0.0, 0.0],
        ),
        (
            ScreenTurn::Right,
            [1.0, 0.0],
            [0.0, 0.0, -2.0],
            [0.0, -2.0, 0.0],
        ),
    ] {
        let mut sampler = MotionSampler::default();
        sampler.set_turn(turn);
        sampler.read(still([down[0], down[1], 0.0]));
        assert_eq!(take(&mut sampler).down, [0, -64, 0], "{turn:?}");
        // The z axis is the same whichever way round the screen is.
        sampler.read(turning(right_side_down));
        assert_eq!(take(&mut sampler).turned, [0, 0, -200], "{turn:?}");
        // Tipping the top away turns about the player's x axis, right-handed.
        sampler.read(turning(away));
        assert_eq!(take(&mut sampler).turned, [-200, 0, 0], "{turn:?}");
    }
}

#[test]
fn turning_the_screen_moves_the_way_down_at_once() {
    let mut sampler = MotionSampler::default();
    sampler.read(still([-1.0, 0.0, 0.0]));
    assert_eq!(take(&mut sampler).down, [-64, 0, 0]);
    sampler.set_turn(ScreenTurn::Left);
    sampler.read(still([-1.0, 0.0, 0.0]));
    assert_eq!(take(&mut sampler).down, [0, -64, 0]);
}

#[test]
fn a_still_phone_records_the_same_value_every_tick() {
    let mut sampler = MotionSampler::default();
    let half = 0.5 / 64.0;
    let mut seen = Vec::new();
    for tick in 0..200 {
        // On the edge between two steps, with noise of a tenth of a step and a slow drift of the gyroscope.
        let noise = if tick % 2 == 0 { 0.1 } else { -0.1 } / 64.0;
        sampler.read(MotionReading {
            turned: [0.005, -0.005, 0.0],
            ..still([half + noise, -1.0, noise])
        });
        seen.push(take(&mut sampler));
    }
    assert!(seen.iter().all(|m| *m == seen[0]), "{seen:?}");
    assert_eq!(seen[0].turned, [0; 3]);
    // A real move is followed.
    sampler.read(still([5.0 / 64.0, -1.0, 0.0]));
    assert_eq!(take(&mut sampler).down, [5, -64, 0]);
}

#[test]
fn slow_turning_is_added_up_and_never_lost() {
    // 0.6 degrees a second, read 240 times a second: a quarter of a hundredth of a degree at a time.
    let mut sampler = MotionSampler::default();
    let mut sum = 0;
    for reading in 0..2400 {
        sampler.read(MotionReading {
            turned: [0.0, 0.0025, 0.0],
            seconds: 1.0 / 240.0,
            ..still([0.0, -1.0, 0.0])
        });
        if reading % 4 == 3 {
            sum += i32::from(take(&mut sampler).turned[1]);
        }
    }
    assert!((599..=600).contains(&sum), "{sum}");
}

#[test]
fn turning_does_not_depend_on_the_frame_rate() {
    let total = |frames: u32| {
        let mut sampler = MotionSampler::default();
        let mut sum = 0;
        for _ in 0..frames {
            sampler.read(MotionReading {
                turned: [90.0 / frames as f32, 0.0, 0.0],
                seconds: 1.0 / frames as f32,
                ..still([0.0, -1.0, 0.0])
            });
            sum += i32::from(take(&mut sampler).turned[0]);
        }
        sum
    };
    for frames in [24, 60, 120] {
        assert!((8999..=9000).contains(&total(frames)), "{frames}");
    }
}

#[test]
fn the_first_tick_of_a_frame_gets_all_the_turning_and_a_frame_with_no_tick_keeps_it() {
    let mut sampler = MotionSampler::default();
    let push = |turned| MotionReading {
        push: 2.0,
        ..turning(turned)
    };
    sampler.read(push([1.0, 0.0, 0.0]));
    sampler.read(push([2.0, 0.0, 0.5]));
    let first = take(&mut sampler);
    assert_eq!((first.turned, first.push), ([300, 0, 50], 32));
    let second = take(&mut sampler);
    assert_eq!(second.turned, [0; 3]);
    assert_eq!((second.down, second.push), (first.down, first.push));
}

#[test]
fn a_jolt_between_two_ticks_is_not_missed() {
    let mut sampler = MotionSampler::default();
    let jolt = |push| MotionReading {
        push,
        ..still([0.0, -1.0, 0.0])
    };
    for push in [0.0, 3.0, 0.5] {
        sampler.read(jolt(push));
    }
    assert_eq!(take(&mut sampler).push, 48);
    assert_eq!(take(&mut sampler).push, 8);
}

#[test]
fn both_stop_at_their_limits_without_paying_the_rest_out_later() {
    let mut sampler = MotionSampler::default();
    sampler.read(MotionReading {
        push: 500.0,
        ..turning([400.0, -400.0, 0.0])
    });
    let most = take(&mut sampler);
    assert_eq!((most.turned, most.push), ([32767, -32767, 0], 255));
    sampler.read(still([-9.0, 9.0, 0.0]));
    let after = take(&mut sampler);
    assert_eq!((after.turned, after.down), ([0; 3], [-127, 127, 0]));
}

#[test]
fn dropped_turning_is_not_saved_up() {
    let mut sampler = MotionSampler::default();
    sampler.read(MotionReading {
        push: 4.0,
        ..turning([10.0, 0.005, 0.0])
    });
    sampler.read(turning([10.0, 0.0, 0.0]));
    sampler.drop_turning();
    let motion = take(&mut sampler);
    assert_eq!((motion.turned, motion.push), ([0; 3], 0));
    assert_eq!(motion.down, [0, -64, 0]);
}

#[test]
fn there_is_no_motion_before_a_reading_or_after_the_sensor_stops() {
    let mut sampler = MotionSampler::default();
    assert_eq!(sampler.take(), None);
    sampler.read(turning([5.0, 0.0, 0.0]));
    sampler.stop();
    assert_eq!(sampler.take(), None);
    sampler.read(still([0.0, 0.0, -1.0]));
    assert_eq!(take(&mut sampler).turned, [0; 3]);
}

#[test]
fn readings_that_are_not_numbers_are_ignored() {
    let mut sampler = MotionSampler::default();
    let bad = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY];
    for v in bad {
        sampler.read(still([v, 0.0, 0.0]));
    }
    assert_eq!(sampler.take(), None);
    sampler.read(still([0.0, -1.0, 0.0]));
    let good = take(&mut sampler);
    for v in bad {
        sampler.read(turning([0.0, v, 1.0]));
        sampler.read(MotionReading {
            push: v,
            ..turning([1.0, 0.0, 0.0])
        });
        sampler.read(MotionReading {
            seconds: v,
            ..turning([1.0, 0.0, 0.0])
        });
    }
    assert_eq!(take(&mut sampler), good);
}

/// Feeds `events` and reads the frame.
fn frame(tilt: &mut MouseTilt, sampler: &mut MotionSampler, events: &[DeviceEvent]) {
    for event in events {
        tilt.event(event);
    }
    if let Some(reading) = tilt.reading(1.0 / 60.0) {
        sampler.read(reading);
    }
}

#[test]
fn holding_alt_and_moving_the_mouse_tilts_a_desktop() {
    use DeviceEvent::{Focus, Key, Pointer};
    let (mut tilt, mut sampler) = (MouseTilt::default(), MotionSampler::default());
    frame(
        &mut tilt,
        &mut sampler,
        &[Pointer([100.0, 100.0]), Pointer([300.0, 90.0])],
    );
    assert_eq!(sampler.take(), None, "nothing until Alt is held");

    let alt = |down| Key(KeyCode::AltLeft, down);
    frame(&mut tilt, &mut sampler, &[alt(true)]);
    let start = take(&mut sampler);
    assert_eq!((start.down, start.turned), ([0, -64, 0], [0; 3]));
    let mut stick = Tilt::default();
    stick.center(Some(start));

    // Right is right side down: clockwise as the player sees it. Up tips the top away.
    frame(&mut tilt, &mut sampler, &[Pointer([360.0, 90.0])]);
    let right = take(&mut sampler);
    assert!(right.down[0] > 10 && right.turned[2] < -1000, "{right:?}");
    assert_eq!((right.turned[0], right.turned[1]), (0, 0), "{right:?}");
    frame(&mut tilt, &mut sampler, &[Pointer([300.0, 30.0])]);
    let away = take(&mut sampler);
    assert!(away.down[0] == 0 && away.down[2] < -10, "{away:?}");
    assert!(stick.stick(Some(away))[1] > game::Fx::ZERO);

    // Let go, or lose the window, and the phone stays as it is.
    frame(
        &mut tilt,
        &mut sampler,
        &[alt(false), Pointer([900.0, 700.0])],
    );
    assert_eq!(
        take(&mut sampler),
        Motion {
            turned: [0; 3],
            ..away
        }
    );
    frame(
        &mut tilt,
        &mut sampler,
        &[alt(true), Focus(false), Pointer([0.0, 0.0])],
    );
    assert_eq!(
        take(&mut sampler),
        Motion {
            turned: [0; 3],
            ..away
        }
    );
}
