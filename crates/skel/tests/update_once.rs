//! Skeletal animation contract test 10 for scripts without mixes or events (rule 13): updating every tick equals
//! updating only at the calls and at the end, for a skeleton created mid-game.

use fixed::Fx;
use skel::conformance::layered;
use skel::{AnimId, Skeleton, SkeletonId, TrackPlay};

fn hero() -> SkeletonId {
    SkeletonId::leak(layered())
}

fn anim(id: SkeletonId, name: &str) -> AnimId {
    id.data().animation(name).expect(name)
}

fn looping(speed: Fx) -> TrackPlay {
    TrackPlay {
        looping: true,
        speed,
        ..TrackPlay::default()
    }
}

type Call = (u32, fn(&mut Skeleton, SkeletonId));

fn play(sk: &mut Skeleton, id: SkeletonId, track: usize, name: &str, p: TrackPlay, queue: bool) {
    let a = anim(id, name);
    if queue {
        sk.queue(track, a, p);
    } else {
        sk.set(track, a, p);
    }
}

fn stopped() -> TrackPlay {
    TrackPlay {
        speed: Fx::ZERO,
        ..TrackPlay::default()
    }
}

fn delayed(delay: u32) -> TrackPlay {
    TrackPlay {
        delay,
        ..TrackPlay::default()
    }
}

/// Calls at their ticks: queues behind looping, non-looping and speed-0 entries, behind an entry that ended long
/// before the call, with delay 0 on an empty track and on an empty track with a delay, then a clear.
fn script() -> Vec<Call> {
    vec![
        (5000, |s, id| {
            play(s, id, 0, "walk", looping(Fx::ONE), false)
        }),
        (5010, |s, id| play(s, id, 0, "idle", delayed(30), true)),
        (5100, |s, id| {
            play(s, id, 0, "hurt", TrackPlay::default(), false)
        }),
        (5100, |s, id| play(s, id, 0, "aim", delayed(10), true)),
        (5100, |s, id| play(s, id, 0, "walk", delayed(5), true)),
        (5200, |s, id| play(s, id, 1, "aim", stopped(), false)),
        (5200, |s, id| play(s, id, 1, "hurt", delayed(0), true)),
        (5300, |s, id| {
            play(s, id, 0, "hurt", TrackPlay::default(), false)
        }),
        (5900, |s, id| play(s, id, 0, "idle", delayed(0), true)),
        (5400, |s, id| play(s, id, 2, "aim", delayed(0), true)),
        (5400, |s, id| play(s, id, 3, "hurt", delayed(25), true)),
        (5400, |s, id| play(s, id, 3, "walk", delayed(7), true)),
        (5950, |s, _| s.clear(3, 0)),
    ]
}

fn run(every_tick: bool) -> Skeleton {
    let id = hero();
    let mut calls = script();
    calls.sort_by_key(|c| c.0);
    let mut sk = Skeleton::new(id, 7, 60, 5000);
    let mut last = 5000;
    for (tick, call) in calls {
        if every_tick {
            (last..=tick).for_each(|t| sk.advance(t, &mut Vec::new()));
        } else {
            sk.advance(tick, &mut Vec::new());
        }
        last = tick;
        call(&mut sk, id);
    }
    if every_tick {
        (last..=6000).for_each(|t| sk.advance(t, &mut Vec::new()));
    } else {
        sk.advance(6000, &mut Vec::new());
    }
    sk
}

#[test]
fn update_once_equals_update_every_tick() {
    let once = run(false);
    let every = run(true);
    assert_eq!(once.anim(), every.anim());
    let tracks = &once.anim().tracks;
    // Track 1's queued entry waits behind a speed-0 entry for ever; track 3 was cleared.
    assert_eq!(tracks[1].queue.len(), 1);
    assert!(tracks[3].current.is_none() && tracks[3].queue.is_empty());
    // Track 2's entry, queued with no delay on an empty track, started at once.
    let aim = tracks[2].current.clone().expect("aim");
    assert_eq!((aim.start, aim.queued_at), (5400, 5400));
    // On track 0, idle was queued at 5900 behind hurt (300 ms from 5300, which ended at 5318): it starts at 5900.
    let idle = tracks[0].current.clone().expect("idle");
    assert_eq!((idle.start, idle.queued_at), (5900, 5900));
}
