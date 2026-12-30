//! A track can move any bones of a large skeleton, and what it moves is saved and hashed.

use assets3d::{RawClipAsset3d, RawInterp3d, RawTrack3d, RawTrackKind3d};
use fixed::{Affine3, Fx, QuatFx, StateHash, Vec3Fx};
use game::StateHasher;
use skel3d::{AnimState3d, Bone3dId, BoneData3d, SkeletonData3d};

/// Bones without parents, and a clip that lifts each of them.
fn rig(bones: u16) -> SkeletonData3d {
    let bone = |i: u16| BoneData3d {
        name: format!("b{i}"),
        parent: None,
        rest_pos: Vec3Fx::ZERO,
        rest_rot: QuatFx::IDENTITY,
        rest_scale: Vec3Fx::ONE,
        inverse_bind: Affine3::IDENTITY,
    };
    let track = |joint: u16| RawTrack3d {
        joint,
        interp: RawInterp3d::Step,
        times_us: vec![0],
        values: RawTrackKind3d::Translation(vec![Vec3Fx::Y]),
        tangents: None,
    };
    let clip = RawClipAsset3d {
        name: "lift".into(),
        duration_us: 0,
        tracks: (0..bones).map(track).collect(),
        events: Vec::new(),
    };
    let rig = SkeletonData3d::new((0..bones).map(bone).collect()).unwrap();
    rig.with_clips(vec![clip]).unwrap()
}

fn moved(state: &AnimState3d, rig: &SkeletonData3d) -> Vec<usize> {
    let local = state.evaluate(rig).local;
    let up = |(i, l): (usize, &skel3d::BoneTrs3d)| (l.pos.y > Fx::ZERO).then_some(i);
    local.iter().enumerate().filter_map(up).collect()
}

fn hash(state: &AnimState3d) -> StateHash {
    let mut h = StateHasher::new();
    state.hash_into(&mut h);
    h.finish()
}

fn playing(bones: impl IntoIterator<Item = u16>) -> AnimState3d {
    let mut state = AnimState3d::new();
    state.play(0, 0, true);
    state.set_track_bones(0, bones.into_iter().map(Bone3dId));
    state
}

#[test]
fn a_track_moves_the_bones_that_it_was_given_and_no_others() {
    let rig = rig(300);
    let lists: [&[u16]; 6] = [
        &[],
        &[3],
        &[63, 64, 65],
        &[299, 0, 128, 299],
        &[127],
        &[256],
    ];
    for list in lists {
        let mut wanted: Vec<usize> = list.iter().map(|b| usize::from(*b)).collect();
        wanted.sort_unstable();
        wanted.dedup();
        assert_eq!(moved(&playing(list.iter().copied()), &rig), wanted);
    }
    // The first 64 are not all of them, though they fill the mask.
    assert_eq!(moved(&playing(0..64), &rig), (0..64).collect::<Vec<_>>());
    assert_eq!(moved(&playing(0..300), &rig), (0..300).collect::<Vec<_>>());
    // A bone that the skeleton does not have is no trouble.
    assert_eq!(moved(&playing([7, 65_535]), &rig), [7]);
}

#[test]
fn a_mask_takes_the_place_of_a_list() {
    let rig = rig(100);
    let mut state = playing([80, 90]);
    state.set_track_mask(0, 0b101);
    assert_eq!(moved(&state, &rig), [0, 2]);
    state.set_track_bones(0, [Bone3dId(80)]);
    state.set_track_mask(0, u64::MAX);
    assert_eq!(moved(&state, &rig).len(), 100);
}

#[test]
fn the_same_bones_are_the_same_state_however_they_were_given() {
    let mut masked = playing([]);
    masked.set_track_mask(0, 0b1001);
    assert_eq!(playing([3, 0, 3]), masked);
    assert_eq!(hash(&playing([3, 0, 3])), hash(&masked));
    assert_eq!(playing([200, 70]), playing([70, 200, 70]));

    let mut whole = playing([]);
    whole.set_track_mask(0, u64::MAX);
    let all = [
        whole,
        playing(0..64),
        playing(0..65),
        playing([64]),
        playing([128]),
        playing([]),
    ];
    for (i, a) in all.iter().enumerate() {
        for b in &all[..i] {
            assert_ne!(hash(a), hash(b));
        }
    }
}

#[test]
fn a_saved_track_keeps_its_bones() {
    let rig = rig(300);
    for state in [playing([5, 64, 299]), playing(0..64), playing([2])] {
        let text = serde_json::to_string(&state).unwrap();
        let read: AnimState3d = serde_json::from_str(&text).unwrap();
        assert_eq!(read, state);
        assert_eq!(hash(&read), hash(&state));
        assert_eq!(moved(&read, &rig), moved(&state, &rig));
    }
}
