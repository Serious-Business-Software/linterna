//! Skeletal animation contract test 12 (rule 16) and the event half of test 10: event keys, `skel.loop` and
//! `skel.complete` fire once each, on their own ticks, in rule 16's order, whether `advance` runs every tick or once
//! after a jump.

use fixed::Fx;
use skel::conformance::layered;
use skel::{Animation, EventValues, FiredEvent, Skeleton, SkeletonId, Timeline, TrackPlay};

/// `layered` plus `edges` (one second, keys at 0, 500 ms and 1 s) and `blip` (no length, a key at 0).
fn rig() -> SkeletonId {
    let mut data = layered();
    let step = data
        .events
        .iter()
        .position(|e| e.name == "step")
        .expect("step") as u16;
    let key = |t: u32, int: i32| (t, step, EventValues { int, string: None });
    let anim = |name: &str, duration_us, keys| Animation {
        name: name.to_string(),
        duration_us,
        timelines: vec![Timeline::Event { keys }],
    };
    data.animations.push(anim(
        "edges",
        1_000_000,
        vec![key(0, 0), key(500_000, 1), key(1_000_000, 2)],
    ));
    data.animations.push(anim("blip", 0, vec![key(0, 9)]));
    data.animations.sort_by(|a, b| a.name.cmp(&b.name));
    SkeletonId::leak(data)
}

fn play(looping: bool, mix_ticks: u32) -> TrackPlay {
    TrackPlay {
        looping,
        mix_ticks,
        ..TrackPlay::default()
    }
}

fn set(sk: &mut Skeleton, track: usize, name: &str, p: TrackPlay) {
    let id = sk.data().data().animation(name).expect(name);
    sk.set(track, id, p);
}

/// `(tick, track, name, int)` of each event.
fn brief(events: &[FiredEvent]) -> Vec<(u32, u8, &'static str, i32)> {
    events
        .iter()
        .map(|e| (e.tick, e.track, e.name, e.values.int))
        .collect()
}

fn every_tick(sk: &mut Skeleton, to: u32) -> Vec<FiredEvent> {
    let mut out = Vec::new();
    (sk.anim().now + 1..=to).for_each(|t| sk.advance(t, &mut out));
    out
}

#[test]
fn keys_fire_once_per_pass_and_wrap_in_order() {
    let id = rig();
    // 50 ticks per second: 20 ms a tick, so `edges` wraps every 50 ticks.
    let mut sk = Skeleton::new(id, 3, 50, 100);
    set(&mut sk, 0, "edges", play(true, 0));
    let events = every_tick(&mut sk, 150);
    let expect = vec![
        (100, 0, "step", 0),
        (125, 0, "step", 1),
        (150, 0, "step", 2),
        (150, 0, "skel.loop", 0),
        (150, 0, "step", 0),
    ];
    assert_eq!(brief(&events), expect);
    assert_eq!(events[0].event, id.data().event("step"));
    assert_eq!(events[3].event, None);
}

#[test]
fn a_zero_length_entry_fires_its_key_and_completes_once_on_the_next_update() {
    let id = rig();
    let mut sk = Skeleton::new(id, 0, 60, 10);
    set(&mut sk, 2, "blip", play(false, 0));
    let mut out = Vec::new();
    sk.advance(15, &mut out);
    assert_eq!(
        brief(&out),
        vec![(10, 2, "step", 9), (10, 2, "skel.complete", 2)]
    );
    out.clear();
    sk.advance(16, &mut out);
    assert!(out.is_empty());
    // `hurt` (300 ms, a key at 0) completes on tick 15 at 50 ticks per second, once.
    let mut sk = Skeleton::new(id, 0, 50, 0);
    set(&mut sk, 0, "hurt", play(false, 0));
    let names: Vec<_> = brief(&every_tick(&mut sk, 100));
    assert_eq!(names, vec![(0, 0, "ouch", 5), (15, 0, "skel.complete", 0)]);
}

#[test]
fn a_long_jump_fires_every_passed_event_and_tracks_sort() {
    let id = rig();
    let start = |sk: &mut Skeleton| {
        set(sk, 1, "edges", play(true, 0));
        set(sk, 0, "edges", play(true, 0));
    };
    let mut once = Skeleton::new(id, 0, 50, 100);
    start(&mut once);
    let mut jumped = Vec::new();
    once.advance(1100, &mut jumped);
    let mut every = Skeleton::new(id, 0, 50, 100);
    start(&mut every);
    let stepped = every_tick(&mut every, 1100);
    assert_eq!(jumped, stepped);
    assert_eq!(once, every);
    let loops = jumped.iter().filter(|e| e.name == "skel.loop").count();
    assert_eq!(loops, 2 * 20, "one per loop per track");
    assert_eq!(
        brief(&jumped[..2]),
        vec![(100, 0, "step", 0), (100, 1, "step", 0)]
    );
}

#[test]
fn a_mixing_out_entry_fires_only_below_one_half() {
    let id = rig();
    // `edges`' middle key belongs to tick 125, five ticks into the mix to `idle`: r = 5 / mix is below one half
    // only for a mix of 11 ticks or more.
    for (mix, fires) in [(9, false), (10, false), (11, true)] {
        let mut sk = Skeleton::new(id, 0, 50, 100);
        set(&mut sk, 0, "edges", play(true, 0));
        every_tick(&mut sk, 120);
        set(&mut sk, 0, "idle", play(true, mix));
        let events = every_tick(&mut sk, 200);
        let mid = events.iter().any(|e| e.values.int == 1);
        assert_eq!(mid, fires, "mix of {mix} ticks");
    }
}

type Call = (u32, fn(&mut Skeleton));

#[test]
fn scripted_events_are_the_same_updated_once_or_every_tick() {
    let script: Vec<Call> = vec![
        (100, |s| set(s, 0, "walk", play(true, 0))),
        (130, |s| set(s, 0, "edges", play(true, 9))),
        (130, |s| {
            let blip = s.data().data().animation("blip").expect("blip");
            s.queue(1, blip, play(false, 0));
            let hurt = s.data().data().animation("hurt").expect("hurt");
            s.queue(
                1,
                hurt,
                TrackPlay {
                    delay: 3,
                    ..play(false, 4)
                },
            );
            let walk = s.data().data().animation("walk").expect("walk");
            s.queue(
                1,
                walk,
                TrackPlay {
                    speed: Fx(98304),
                    ..play(true, 6)
                },
            );
        }),
        (400, |s| s.clear(0, 20)),
        (405, |s| set(s, 0, "edges", play(false, 8))),
    ];
    let run = |every: bool| {
        let mut sk = Skeleton::new(rig(), 0, 60, 100);
        let mut out = Vec::new();
        for (tick, call) in &script {
            if every {
                out.extend(every_tick(&mut sk, *tick));
            } else {
                sk.advance(*tick, &mut out);
            }
            call(&mut sk);
        }
        if every {
            out.extend(every_tick(&mut sk, 2000));
        } else {
            sk.advance(2000, &mut out);
        }
        (sk, out)
    };
    let (a, a_events) = run(false);
    let (b, b_events) = run(true);
    assert_eq!(a_events, b_events);
    assert_eq!(a, b);
    assert!(a_events.iter().any(|e| e.name == "skel.complete"));
    assert!(a_events.iter().any(|e| e.name == "ouch"));
}
