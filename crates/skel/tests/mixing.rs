//! Skeletal animation contract test 11 (rules 13, 14): crossfades follow rule 14's formula and never pass through
//! setup for a channel both entries key; a channel one entry keys fades between `base` and its result; Replace and
//! Add mixes have no jump at either end; a clear fades to `base`; a set during a mix drops the oldest; Add tracks
//! add deltas and multiply scale by the key; attachment swaps happen once at one half; rotation mixes go the short
//! way.

use fixed::{Fx, Sat};
use skel::conformance::layered;
use skel::{
    Animation, Blend, BoneChannel, Curve, Key, Local, Skeleton, SkeletonId, Timeline, TrackPlay,
};

const U: i64 = 65536;

fn bone(arm: u16, channel: BoneChannel, value: i64) -> Timeline {
    let key = Key {
        time_us: 0,
        value,
        curve: Curve::Linear,
    };
    Timeline::Bone {
        bone: arm,
        channel,
        keys: vec![key],
    }
}

/// `layered` with three one-key animations on the arm: `a`, `b` and `plus`.
fn rig() -> (SkeletonId, u16, Local) {
    let mut data = layered();
    let arm = data.bone("arm").expect("arm").index() as u16;
    let head = data.slot("head").expect("head").index() as u16;
    let setup = data.bones[usize::from(arm)].setup;
    let anim = |name: &str, timelines| Animation {
        name: name.to_string(),
        duration_us: 1_000_000,
        timelines,
    };
    data.animations.push(anim(
        "a",
        vec![
            bone(arm, BoneChannel::X, 2 * U),
            bone(arm, BoneChannel::Y, U),
            bone(arm, BoneChannel::Rotate, 0),
            Timeline::Attachment {
                slot: head,
                keys: vec![(0, Some("head_hurt".to_string()))],
            },
        ],
    ));
    data.animations.push(anim(
        "b",
        vec![
            bone(arm, BoneChannel::X, 4 * U),
            bone(arm, BoneChannel::Rotate, 350 * U),
        ],
    ));
    data.animations.push(anim(
        "plus",
        vec![
            bone(arm, BoneChannel::X, U),
            bone(arm, BoneChannel::Rotate, 10 * U),
            bone(arm, BoneChannel::ScaleX, 2 * U),
            bone(arm, BoneChannel::ShearX, 6 * U),
        ],
    ));
    data.animations.sort_by(|a, b| a.name.cmp(&b.name));
    (SkeletonId::leak(data), arm, setup)
}

fn play(blend: Blend, weight: Fx, mix_ticks: u32) -> TrackPlay {
    TrackPlay {
        looping: true,
        blend,
        weight,
        mix_ticks,
        ..TrackPlay::default()
    }
}

fn set(sk: &mut Skeleton, track: usize, name: &str, p: TrackPlay) {
    let id = sk.data().data().animation(name).expect(name);
    sk.set(track, id, p);
}

fn arm_at(sk: &mut Skeleton, arm: u16, tick: u32) -> Local {
    sk.advance(tick, &mut Vec::new());
    sk.channels(&mut Sat::default()).locals[usize::from(arm)]
}

fn plus(base: Fx, units: i64) -> Fx {
    Fx((i64::from(base.raw()) + units) as i32)
}

#[test]
fn crossfade_follows_the_formula() {
    let (id, arm, s) = rig();
    let head = usize::from(id.data().slot("head").expect("head").index() as u16);
    let mut sk = Skeleton::new(id, 0, 60, 0);
    set(&mut sk, 0, "a", play(Blend::Replace, Fx::ONE, 0));
    sk.advance(10, &mut Vec::new());
    set(&mut sk, 0, "b", play(Blend::Replace, Fx::ONE, 20));
    let start = arm_at(&mut sk, arm, 10);
    assert_eq!(
        (start.x, start.y, start.rotation),
        (plus(s.x, 2 * U), plus(s.y, U), s.rotation)
    );
    let mut mid = start;
    for tick in 11..30 {
        let l = arm_at(&mut sk, arm, tick);
        if tick == 20 {
            mid = l;
        }
        assert!(
            l.x > plus(s.x, 2 * U) && l.x < plus(s.x, 4 * U),
            "tick {tick}: never through setup"
        );
        assert!(l.y < plus(s.y, U) && l.y > s.y, "tick {tick}");
        let hurt = sk.pose().slots[head].attachment.as_deref() == Some("head_hurt");
        assert_eq!(
            hurt,
            tick < 20,
            "tick {tick}: the swap happens once, at one half"
        );
    }
    assert_eq!(mid.x, plus(s.x, 3 * U));
    assert_eq!(mid.y, plus(s.y, U / 2));
    // The short way from setup to setup + 350 is 10 degrees back: halfway is 5 back.
    assert_eq!(mid.rotation, plus(s.rotation, -5 * U));
    let end = arm_at(&mut sk, arm, 30);
    assert_eq!((end.x, end.y), (plus(s.x, 4 * U), s.y));
    assert!(sk.anim().tracks[0].previous.is_none());
}

#[test]
fn a_set_during_a_mix_drops_the_oldest_and_a_clear_fades_to_base() {
    let (id, arm, s) = rig();
    let mut sk = Skeleton::new(id, 0, 60, 0);
    set(&mut sk, 0, "a", play(Blend::Replace, Fx::ONE, 0));
    set(&mut sk, 0, "b", play(Blend::Replace, Fx::ONE, 20));
    sk.advance(5, &mut Vec::new());
    set(&mut sk, 0, "plus", play(Blend::Replace, Fx::ONE, 20));
    let track = &sk.anim().tracks[0];
    let names = |e: &Option<skel::Entry>| e.as_ref().map(|e| e.animation);
    assert_eq!(
        names(&track.previous),
        Some(id.data().animation("b").expect("b"))
    );
    assert_eq!(track.mix_start, 5);
    let mut sk = Skeleton::new(id, 0, 60, 0);
    set(&mut sk, 0, "a", play(Blend::Replace, Fx::ONE, 0));
    sk.advance(10, &mut Vec::new());
    sk.clear(0, 20);
    assert_eq!(arm_at(&mut sk, arm, 20).x, plus(s.x, U));
    assert_eq!(arm_at(&mut sk, arm, 30), s);
    assert!(sk.anim().tracks[0].current.is_none() && sk.anim().tracks[0].previous.is_none());
}

#[test]
fn add_tracks_add_deltas_and_multiply_scale() {
    let (id, arm, s) = rig();
    let mut sk = Skeleton::new(id, 0, 60, 0);
    set(&mut sk, 0, "a", play(Blend::Replace, Fx::ONE, 0));
    set(&mut sk, 1, "plus", play(Blend::Add, Fx(32768), 0));
    let l = arm_at(&mut sk, arm, 3);
    assert_eq!(l.x, plus(s.x, 2 * U + U / 2));
    assert_eq!(l.rotation, plus(s.rotation, 5 * U));
    assert_eq!(l.scale_x, s.scale_x.mul_sat(Fx(3 * U as i32 / 2)));
    assert_eq!(l.shear_x, plus(s.shear_x, 3 * U));
    assert_eq!(
        l.y,
        plus(s.y, U),
        "an Add entry leaves channels it does not key"
    );
    let head = usize::from(id.data().slot("head").expect("head").index() as u16);
    assert_eq!(
        sk.pose().slots[head].attachment.as_deref(),
        Some("head_hurt")
    );
}

#[test]
fn replace_and_add_mixes_have_no_jump_at_either_end() {
    let (id, arm, _) = rig();
    for (from, to) in [(Blend::Replace, Blend::Add), (Blend::Add, Blend::Replace)] {
        let mut sk = Skeleton::new(id, 0, 60, 0);
        set(&mut sk, 0, "a", play(from, Fx::ONE, 0));
        let before = arm_at(&mut sk, arm, 10);
        set(&mut sk, 0, "plus", play(to, Fx::ONE, 20));
        assert_eq!(
            arm_at(&mut sk, arm, 10),
            before,
            "{from:?} to {to:?} at r = 0"
        );
        let mut alone = Skeleton::new(id, 0, 60, 30);
        set(&mut alone, 0, "plus", play(to, Fx::ONE, 0));
        let target = arm_at(&mut alone, arm, 30);
        let last = arm_at(&mut sk, arm, 29);
        assert!(
            (last.x.raw() - target.x.raw()).abs() < 65536 / 10,
            "{from:?} to {to:?} near r = 1"
        );
        assert_eq!(
            arm_at(&mut sk, arm, 30),
            target,
            "{from:?} to {to:?} at r = 1"
        );
    }
}

type Call = (u32, fn(&mut Skeleton));

fn mixed(mix_ticks: u32, delay: u32, looping: bool) -> TrackPlay {
    TrackPlay {
        looping,
        mix_ticks,
        delay,
        ..TrackPlay::default()
    }
}

/// Test 10's mixed scripts: sets with mixes, queued entries that mix in when promoted, a clear with a mix and a set
/// on the track it left mixing out.
fn script() -> Vec<Call> {
    vec![
        (100, |s| set(s, 0, "walk", mixed(0, 0, true))),
        (110, |s| set(s, 0, "aim", mixed(12, 0, false))),
        (110, |s| {
            let idle = s.data().data().animation("idle").expect("idle");
            s.queue(0, idle, mixed(15, 4, true))
        }),
        (200, |s| set(s, 1, "hurt", mixed(0, 0, true))),
        (205, |s| s.clear(1, 30)),
        (215, |s| set(s, 1, "a", mixed(10, 0, true))),
        (300, |s| s.clear(0, 0)),
    ]
}

fn run(every_tick: bool) -> Skeleton {
    let (id, _, _) = rig();
    let mut sk = Skeleton::new(id, 0, 60, 100);
    let mut last = 100;
    for (tick, call) in script() {
        if every_tick {
            (last..=tick).for_each(|t| sk.advance(t, &mut Vec::new()));
        } else {
            sk.advance(tick, &mut Vec::new());
        }
        last = tick;
        call(&mut sk);
    }
    sk
}

#[test]
fn mixed_scripts_update_once_equals_every_tick() {
    let (once, every) = (run(false), run(true));
    assert_eq!(once.anim(), every.anim());
    assert_eq!(once.pose(), every.pose());
    // Track 1 was cleared mid-mix and set again with a mix, which restarted the mix; it has since ended.
    let track = &once.anim().tracks[1];
    assert!(track.previous.is_none());
    assert_eq!((track.mix_start, track.mix_ticks), (215, 10));
    for end in [320, 400] {
        let (mut a, mut b) = (once.clone(), every.clone());
        a.advance(end, &mut Vec::new());
        (300..=end).for_each(|t| b.advance(t, &mut Vec::new()));
        assert_eq!(a, b);
        assert_eq!(a.pose(), b.pose());
    }
}
