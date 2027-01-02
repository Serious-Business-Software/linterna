use assets3d::{RawClipAsset3d, RawEvent3d, RawInterp3d, RawTrack3d, RawTrackKind3d};
use fixed::{Affine3, Angle, Fx, QuatFx, Vec3Fx};
use game::StateHasher;
use skel3d::{
    BlendPoint1d, BlendSpace1d, Bone3dId, BoneData3d, Clip3dId, SkeletonData3d, SyncClock3d,
    SyncEventMode3d, SyncPhase3d,
};

fn leg_swing_clip(
    name: &str,
    duration_us: u64,
    amp_deg: i32,
    phase_shift_num: u64,
    phase_shift_den: u64,
    left_us: u64,
    right_us: u64,
) -> RawClipAsset3d {
    // 17 keyframes around one cycle: left thigh = +amp*cos(2pi*t), right thigh = -amp*cos(2pi*t).
    let steps = 16usize;
    let mut times = Vec::with_capacity(steps + 1);
    let mut left_rots = Vec::with_capacity(steps + 1);
    let mut right_rots = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let t = duration_us * i as u64 / steps as u64;
        times.push(t);
        let base_turn = ((i as u64) << 32) / steps as u64;
        let shift = (phase_shift_num << 32) / phase_shift_den;
        let ang = Angle::from_bits(base_turn.wrapping_sub(shift) as u32);
        let c = ang.cos();
        let l_deg = c.mul_sat(Fx::from_int(amp_deg));
        let r_deg = l_deg.neg();
        left_rots.push(QuatFx::from_axis_angle(
            Vec3Fx::X,
            Angle::from_degrees_fx(l_deg),
        ));
        right_rots.push(QuatFx::from_axis_angle(
            Vec3Fx::X,
            Angle::from_degrees_fx(r_deg),
        ));
    }
    RawClipAsset3d {
        name: name.into(),
        duration_us,
        tracks: vec![
            RawTrack3d {
                joint: 1,
                interp: RawInterp3d::Linear,
                times_us: times.clone(),
                values: RawTrackKind3d::Rotation(left_rots),
                tangents: None,
            },
            RawTrack3d {
                joint: 2,
                interp: RawInterp3d::Linear,
                times_us: times,
                values: RawTrackKind3d::Rotation(right_rots),
                tangents: None,
            },
        ],
        events: vec![
            RawEvent3d {
                time_us: left_us,
                name: "left_foot".into(),
            },
            RawEvent3d {
                time_us: right_us,
                name: "right_foot".into(),
            },
        ],
    }
}

fn two_leg_rig() -> SkeletonData3d {
    let bones = vec![
        BoneData3d {
            name: "pelvis".into(),
            parent: None,
            rest_pos: Vec3Fx::ZERO,
            rest_rot: QuatFx::IDENTITY,
            rest_scale: Vec3Fx::ONE,
            inverse_bind: Affine3::IDENTITY,
        },
        BoneData3d {
            name: "thigh_l".into(),
            parent: Some(Bone3dId(0)),
            rest_pos: Vec3Fx::new(Fx::ratio(-1, 5), Fx::ZERO, Fx::ZERO),
            rest_rot: QuatFx::IDENTITY,
            rest_scale: Vec3Fx::ONE,
            inverse_bind: Affine3::IDENTITY,
        },
        BoneData3d {
            name: "thigh_r".into(),
            parent: Some(Bone3dId(0)),
            rest_pos: Vec3Fx::new(Fx::ratio(1, 5), Fx::ZERO, Fx::ZERO),
            rest_rot: QuatFx::IDENTITY,
            rest_scale: Vec3Fx::ONE,
            inverse_bind: Affine3::IDENTITY,
        },
    ];
    let rig = SkeletonData3d::new(bones).expect("rig");
    // walk: 1.0s, left_foot at 0.0s, right_foot at 0.5s
    let walk = leg_swing_clip("walk", 1_000_000, 30, 0, 1, 0, 500_000);
    // run: 0.6s (different length!), left_foot at 0.0s, right_foot at 0.3s
    let run = leg_swing_clip("run", 600_000, 50, 0, 1, 0, 300_000);
    // run_offset: 0.6s AND starts 180 degrees out of phase (left_foot at 0.3s, right_foot at 0.0s)
    let run_offset = leg_swing_clip("run_offset", 600_000, 50, 1, 2, 300_000, 0);
    rig.with_clips(vec![walk, run, run_offset]).expect("clips")
}

#[test]
fn sync_keeps_different_length_clips_in_step_without_stride_cancellation() {
    let rig = two_leg_rig();
    let space = BlendSpace1d::new([
        BlendPoint1d::new(Clip3dId(0), Fx::ONE),
        BlendPoint1d::new(Clip3dId(1), Fx::from_int(3)),
    ])
    .expect("space");
    let samples = space.weights(Fx::from_int(2)); // 50/50 walk (1.0s) + run (0.6s)
    assert_eq!(samples.len(), 2);

    // Effective cycle duration for 50/50 of 1.0s and 0.6s is 0.8s (800_000 us).
    assert_eq!(SyncClock3d::effective_duration_us(&rig, &samples), 800_000);

    // Over 2.4s (144 ticks = 3 synchronized cycles), synced stride peak stays full (~40 deg).
    let mut clock = SyncClock3d::new();
    let mut events = Vec::new();
    let mut max_sync_deg = Fx::ZERO;
    let mut peak_synced_at_left = Fx::ZERO;
    let mut min_unsync_peak_deg = Fx::from_int(90);

    for tick in 0..144u64 {
        let step = clock.advance(
            &rig,
            &samples,
            &[],
            60,
            SyncEventMode3d::Leader,
            0,
            &mut events,
        );
        let synced = clock.sample_pose(&rig, &samples, &[]);
        let deg_l = synced.local[1]
            .rot
            .angle_between(QuatFx::IDENTITY)
            .to_degrees_fx();
        max_sync_deg = max_sync_deg.max(deg_l);
        if step.next_phase.0.min(step.next_phase.0.wrapping_neg()) < (1u32 << 27) {
            peak_synced_at_left = peak_synced_at_left.max(deg_l);
        }

        // Compare against unsynchronized wall-clock playback: at t = 0.75s, walk is at 0.75 (0 deg)
        // and at t = 0.9s walk is at 0.9 (+24 deg) while run is at 0.3 (-50 deg), opposing each other!
        let t_us = (tick + 1) * 1_000_000 / 60;
        let unsync = space.sample_with_times(&rig, Fx::from_int(2), |s| {
            let dur = rig.clip(s.clip).unwrap().duration_us;
            t_us % dur
        });
        let u_deg = unsync.local[1]
            .rot
            .angle_between(QuatFx::IDENTITY)
            .to_degrees_fx();
        // Around tick 45 (0.75s -> 0.5s difference in phase), check opposing cancellation.
        if (42..=54).contains(&tick) {
            min_unsync_peak_deg = min_unsync_peak_deg.min(u_deg);
        }
    }

    assert!(
        max_sync_deg >= Fx::from_int(38),
        "synced 50/50 of 30 deg and 50 deg should reach ~40 deg, got {max_sync_deg:?}"
    );
    assert!(
        peak_synced_at_left >= Fx::from_int(36),
        "left stride peak should align at phase 0, got {peak_synced_at_left:?}"
    );
    // Leader mode fires 3 left_foot + 3 right_foot = 6 events (no duplicate footsteps from the second clip!).
    let left_ev = rig.event_id("left_foot").unwrap();
    let right_ev = rig.event_id("right_foot").unwrap();
    let left_count = events.iter().filter(|e| e.event == left_ev).count();
    let right_count = events.iter().filter(|e| e.event == right_ev).count();
    assert_eq!(
        left_count, 3,
        "expected 3 left_foot events across 3 cycles, got {left_count}"
    );
    assert_eq!(
        right_count, 3,
        "expected 3 right_foot events across 3 cycles, got {right_count}"
    );
    assert!(min_unsync_peak_deg < Fx::from_int(15));
}

#[test]
fn sync_markers_align_out_of_phase_clips_and_round_trip_hash() {
    let rig = two_leg_rig();
    let left_ev = rig.event_id("left_foot").unwrap();
    let right_ev = rig.event_id("right_foot").unwrap();
    let markers = [left_ev, right_ev];

    // Blend walk (left_foot at 0s) with run_offset (left_foot at 0.3s, 180 deg shifted!).
    let space = BlendSpace1d::new([
        BlendPoint1d::new(Clip3dId(0), Fx::ONE),
        BlendPoint1d::new(Clip3dId(2), Fx::from_int(3)),
    ])
    .expect("space");
    let samples = space.weights(Fx::from_int(2));

    // Without markers at phase 0, walk (+30 deg) and run_offset (-50 deg) fight -> ~10 deg!
    let unaligned = SyncClock3d::at_phase(SyncPhase3d::ZERO).sample_pose(&rig, &samples, &[]);
    let unaligned_deg = unaligned.local[1]
        .rot
        .angle_between(QuatFx::IDENTITY)
        .to_degrees_fx();
    assert!(
        unaligned_deg <= Fx::from_int(12),
        "without markers opposing clips cancel out: {unaligned_deg:?}"
    );

    // With markers [left_foot, right_foot], phase 0 maps walk -> 0s and run_offset -> 0.3s -> ~40 deg!
    let aligned = SyncClock3d::at_phase(SyncPhase3d::ZERO).sample_pose(&rig, &samples, &markers);
    let aligned_deg = aligned.local[1]
        .rot
        .angle_between(QuatFx::IDENTITY)
        .to_degrees_fx();
    assert!(
        aligned_deg >= Fx::from_int(38),
        "with markers opposing clips align cleanly to ~40 deg, got {aligned_deg:?}"
    );

    // Serde + hash round-trip.
    let mut clock = SyncClock3d::new();
    let mut evs = Vec::new();
    let step = clock.advance(
        &rig,
        &samples,
        &markers,
        60,
        SyncEventMode3d::All,
        0,
        &mut evs,
    );
    assert_eq!(step.clips.len(), 2);
    assert_eq!(
        evs.len(),
        2,
        "SyncEventMode3d::All fires both clips' start events"
    );

    let json = serde_json::to_vec(&clock).expect("serialize");
    let decoded: SyncClock3d = serde_json::from_slice(&json).expect("deserialize");
    let (mut h1, mut h2) = (StateHasher::new(), StateHasher::new());
    clock.hash_into(&mut h1);
    decoded.hash_into(&mut h2);
    assert_eq!(h1.finish(), h2.finish());
}
