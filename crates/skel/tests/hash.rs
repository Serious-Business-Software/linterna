//! Skeletal animation contract test 22 (rule 27): changing any field of a skeleton changes its hash, and the same
//! state built twice hashes equal.

use fixed::{Fx, Vec2Fx};
use game::{HashState, StateHasher};
use skel::conformance::{ik_arm, layered};
use skel::{Skeleton, SkeletonId, TrackPlay};

/// One change to a skeleton.
type Edit = Box<dyn Fn(&mut Skeleton)>;

fn hash(sk: &Skeleton) -> String {
    let mut h = StateHasher::new();
    sk.hash(&mut h);
    h.finish().to_hex()
}

/// A skeleton mid-mix with owed events, a queue, a skin, an override, an IK target and a flip.
fn busy(id: SkeletonId) -> Skeleton {
    let data = id.data();
    let anim = |name: &str| data.animation(name).expect(name);
    let mut sk = Skeleton::new(id, 7, 60, 0);
    sk.set(
        0,
        anim("walk"),
        TrackPlay {
            looping: true,
            ..TrackPlay::default()
        },
    );
    sk.advance(20, &mut Vec::new());
    sk.set(
        0,
        anim("idle"),
        TrackPlay {
            mix_ticks: 10,
            ..TrackPlay::default()
        },
    );
    sk.queue(
        0,
        anim("hurt"),
        TrackPlay {
            delay: 30,
            ..TrackPlay::default()
        },
    );
    sk.set(
        1,
        anim("aim"),
        TrackPlay {
            blend: skel::Blend::Add,
            weight: Fx(32768),
            ..TrackPlay::default()
        },
    );
    sk.set_skins(&[data.skin("armor").expect("armor")]);
    sk.set_attachment(data.slot("head").expect("head"), Some("head_hurt"));
    sk.set_flip(true, false);
    sk
}

#[test]
fn the_hash_covers_every_field() {
    let id = SkeletonId::leak(layered());
    let ik = SkeletonId::leak(ik_arm());
    let base = busy(id);
    assert_eq!(hash(&base), hash(&busy(id)), "built twice, hashed equal");
    let data = id.data();
    let edits: Vec<Edit> = vec![
        Box::new(|s| *s = Skeleton::new(s.data(), 8, 60, 0)),
        Box::new(|s| s.set_flip(false, false)),
        Box::new(|s| s.set_flip(true, true)),
        Box::new(|s| s.set_skins(&[])),
        Box::new(|s| s.clear_attachment(data.slot("head").expect("head"))),
        Box::new(|s| s.set_attachment(data.slot("head").expect("head"), None)),
        Box::new(|s| s.clear(1, 0)),
        Box::new(|s| s.clear(0, 3)),
        Box::new(|s| {
            s.queue(
                0,
                data.animation("walk").expect("walk"),
                TrackPlay::default(),
            )
        }),
        Box::new(|s| s.advance(21, &mut Vec::new())),
    ];
    for (i, edit) in edits.iter().enumerate() {
        let mut changed = base.clone();
        edit(&mut changed);
        assert_ne!(hash(&changed), hash(&base), "edit {i}");
    }
    assert_ne!(
        hash(&Skeleton::new(id, 0, 60, 0)),
        hash(&Skeleton::new(id, 0, 30, 0)),
        "tick rate"
    );
    assert_ne!(
        hash(&Skeleton::new(id, 0, 60, 0)),
        hash(&Skeleton::new(ik, 0, 60, 0)),
        "data"
    );
    let mut target = Skeleton::new(ik, 0, 60, 0);
    let plain = hash(&target);
    target.set_ik_target(
        ik.data().ik_constraint("reach").expect("reach"),
        Some(Vec2Fx::new(Fx(1), Fx(0))),
    );
    assert_ne!(hash(&target), plain, "IK target");
}
