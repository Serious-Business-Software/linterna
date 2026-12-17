//! Fixes from the M3 review (rules 8, 13, 14, 16): a set or clear without a mix drops an older entry still mixing
//! out; a deform fades rather than jumping when a crossfade or clear starts; no tick's events repeat at
//! `u32::MAX`; Bezier keys in data built in code are baked when it is leaked.

use fixed::{Fx, Vec2Fx};
use skel::conformance::{layered, weighted};
use skel::{Animation, Bezier, BoneChannel, Curve, Key, Skeleton, SkeletonId, Timeline, TrackPlay};

fn mixed(mix_ticks: u32) -> TrackPlay {
    TrackPlay {
        mix_ticks,
        ..TrackPlay::default()
    }
}

/// `walk` mixing out into `aim` over 10 ticks, 3 ticks in.
fn mid_mix() -> Skeleton {
    let id = SkeletonId::leak(layered());
    let data = id.data();
    let mut sk = Skeleton::new(id, 0, 60, 0);
    sk.set(
        0,
        data.animation("walk").expect("walk"),
        TrackPlay::default(),
    );
    sk.set(0, data.animation("aim").expect("aim"), mixed(10));
    sk.advance(3, &mut Vec::new());
    sk
}

#[test]
fn a_cut_during_a_mix_drops_every_older_entry() {
    let mut sk = mid_mix();
    let idle = sk.data().data().animation("idle").expect("idle");
    sk.set(0, idle, TrackPlay::default());
    assert_eq!(sk.anim().tracks[0].previous, None);
    let mut plain = Skeleton::new(sk.data(), 0, 60, 3);
    plain.set(0, idle, TrackPlay::default());
    assert_eq!(sk.pose(), plain.pose());
    // The same through a queued entry promoted without a mix.
    let mut sk = mid_mix();
    sk.queue(0, idle, TrackPlay::default());
    sk.advance(40, &mut Vec::new());
    assert_eq!(sk.anim().tracks[0].previous, None);
}

#[test]
fn a_clear_without_a_mix_drops_every_older_entry() {
    let mut sk = mid_mix();
    sk.clear(0, 0);
    assert_eq!(sk.anim().tracks[0].previous, None);
    assert_eq!(sk.pose(), Skeleton::new(sk.data(), 0, 60, 3).pose());
    let mut fired = Vec::new();
    sk.advance(200, &mut fired);
    assert!(fired.is_empty(), "{fired:?}");
}

#[test]
fn a_deform_fades_out_without_a_jump() {
    let id = SkeletonId::leak(weighted());
    let mut sk = Skeleton::new(id, 0, 60, 0);
    sk.set(
        0,
        id.data().animation("bend").expect("bend"),
        TrackPlay::default(),
    );
    sk.advance(30, &mut Vec::new());
    let before = sk.pose().deforms[1].clone().expect("a deform");
    sk.clear(0, 10);
    assert_eq!(sk.pose().deforms[1].as_ref(), Some(&before));
    sk.advance(35, &mut Vec::new());
    let half = sk.pose().deforms[1].clone().expect("still fading");
    // Half of `bend`'s own deform at tick 35 (35/60 of 65536, floored, is 38229).
    assert_eq!(half.offsets[0], Vec2Fx::new(Fx(0), Fx(19114)));
}

#[test]
fn no_events_repeat_at_the_last_tick() {
    let id = SkeletonId::leak(layered());
    let mut sk = Skeleton::new(id, 0, 60, u32::MAX - 120);
    let play = TrackPlay {
        looping: true,
        ..TrackPlay::default()
    };
    sk.set(0, id.data().animation("walk").expect("walk"), play);
    let mut fired = Vec::new();
    sk.advance(u32::MAX, &mut fired);
    assert!(!fired.is_empty());
    let mut again = Vec::new();
    sk.advance(u32::MAX, &mut again);
    assert!(again.is_empty(), "{again:?}");
}

#[test]
fn bezier_keys_built_in_code_are_baked() {
    let mut data = layered();
    let arm = data.bone("arm").expect("arm").index() as u16;
    let bezier = Bezier {
        control: [(250_000, 0), (750_000, 4 << 16)],
        baked: Default::default(),
    };
    let keys = vec![
        Key {
            time_us: 0,
            value: 0,
            curve: Curve::Bezier(Box::new(bezier)),
        },
        Key {
            time_us: 1_000_000,
            value: 4 << 16,
            curve: Curve::Linear,
        },
    ];
    data.animations.push(Animation {
        name: "ease".to_string(),
        duration_us: 1_000_000,
        timelines: vec![Timeline::Bone {
            bone: arm,
            channel: BoneChannel::X,
            keys,
        }],
    });
    data.animations.sort_by(|a, b| a.name.cmp(&b.name));
    let id = SkeletonId::leak(data);
    let mut sk = Skeleton::new(id, 0, 60, 0);
    sk.set(
        0,
        id.data().animation("ease").expect("ease"),
        TrackPlay::default(),
    );
    sk.advance(15, &mut Vec::new());
    let mut sat = fixed::Sat::default();
    let x = sk.channels(&mut sat).locals[usize::from(arm)].x;
    let setup = id.data().bones[usize::from(arm)].setup.x;
    // A quarter of the way along this ease is about 0.729 (linear, or unbaked, gives 1); bone translations key
    // offsets from setup.
    assert!(
        (x.raw() - setup.raw() - 47803).abs() <= 700,
        "{x:?} from {setup:?}"
    );
}
