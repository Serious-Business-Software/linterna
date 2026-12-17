//! Skeletal animation contract test 9 (rule 12): the playhead is a closed form of the tick count that never drifts,
//! looping wraps exactly, and a non-looping entry ends on its own tick.

use fixed::Fx;
use skel::conformance::layered;
use skel::{Entry, TrackPlay};

fn looping(speed: Fx) -> TrackPlay {
    TrackPlay {
        looping: true,
        speed,
        ..TrackPlay::default()
    }
}

#[test]
fn playhead_never_drifts() {
    let data = layered();
    let walk = data.animation("walk").expect("walk");
    let duration = u128::from(data.animations[walk.index()].duration_us);
    let speeds = [Fx::ONE, Fx(32768), Fx::from_decimal("1.3").expect("1.3")];
    for rate in [60u32, 50] {
        for speed in speeds {
            for looped in [true, false] {
                let play = TrackPlay {
                    looping: looped,
                    ..looping(speed)
                };
                let entry = Entry::new(walk, play, 0);
                let n = 10_000_000;
                let elapsed =
                    u128::from(n) * 1_000_000 * speed.raw() as u128 / (65536 * u128::from(rate));
                let expect = if looped {
                    elapsed % duration
                } else {
                    elapsed.min(duration)
                };
                assert_eq!(entry.elapsed_us(n, rate) as u128, elapsed);
                assert_eq!(u128::from(entry.time_us(n, duration as u32, rate)), expect);
            }
        }
    }
}

#[test]
fn looping_wraps_exactly_and_entries_end_on_their_tick() {
    let walk = layered().animation("walk").expect("walk");
    let entry = Entry::new(walk, looping(Fx::ONE), 100);
    // 50 ticks per second at speed 1: 20 ms a tick, so the one-second walk wraps every 50 ticks.
    assert_eq!(entry.time_us(149, 1_000_000, 50), 980_000);
    assert_eq!(entry.time_us(150, 1_000_000, 50), 0);
    assert_eq!(entry.time_us(100 + 50 * 1000, 1_000_000, 50), 0);
    assert_eq!(entry.time_us(150, 0, 50), 0);
    assert_eq!(entry.end_tick(1_000_000, 50), None);
    let once = Entry::new(walk, TrackPlay::default(), 100);
    assert_eq!(once.end_tick(1_000_000, 50), Some(150));
    assert_eq!(once.end_tick(1_000_000, 60), Some(160));
    assert_eq!(once.end_tick(0, 50), Some(100));
    assert_eq!(once.time_us(400, 1_000_000, 50), 1_000_000);
    let stopped = TrackPlay {
        speed: Fx::ZERO,
        ..TrackPlay::default()
    };
    let held = Entry::new(walk, stopped, 100);
    assert_eq!(held.end_tick(0, 50), None);
    assert_eq!(held.time_us(1_000_000, 1_000_000, 50), 0);
    let backwards = TrackPlay {
        speed: Fx(-65536),
        weight: Fx(70000),
        ..TrackPlay::default()
    };
    let clamped = Entry::new(walk, backwards, 100);
    assert_eq!((clamped.speed, clamped.weight), (Fx::ZERO, Fx::ONE));
    assert_eq!((clamped.start, clamped.queued_at), (100, 100));
    assert!(clamped.start_events_owed);
}
