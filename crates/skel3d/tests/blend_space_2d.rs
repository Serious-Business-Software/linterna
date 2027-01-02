use assets3d::{RawClipAsset3d, RawInterp3d, RawTrack3d, RawTrackKind3d};
use fixed::{Affine3, Angle, Fx, QuatFx, Vec2Fx, Vec3Fx};
use skel3d::{
    BlendPoint2d, BlendSpace2d, Bone3dId, BoneData3d, Clip3dId, Skel3dError, SkeletonData3d,
};

fn v2(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(Fx::from_int(x), Fx::from_int(y))
}

fn locomotion_2d_rig() -> SkeletonData3d {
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
            name: "torso".into(),
            parent: Some(Bone3dId(0)),
            rest_pos: Vec3Fx::ZERO,
            rest_rot: QuatFx::IDENTITY,
            rest_scale: Vec3Fx::ONE,
            inverse_bind: Affine3::IDENTITY,
        },
    ];
    let rig = SkeletonData3d::new(bones).expect("rig");
    let mk = |name: &str, x: i32, y: i32| RawClipAsset3d {
        name: name.into(),
        duration_us: 1_000_000,
        tracks: vec![RawTrack3d {
            joint: 1,
            interp: RawInterp3d::Linear,
            times_us: vec![0, 1_000_000],
            values: RawTrackKind3d::Translation(vec![
                Vec3Fx::new(Fx::from_int(x), Fx::ZERO, Fx::from_int(-y)),
                Vec3Fx::new(Fx::from_int(x), Fx::ZERO, Fx::from_int(-y)),
            ]),
            tangents: None,
        }],
        events: vec![],
    };
    rig.with_clips(vec![
        mk("idle", 0, 0),
        mk("walk_f", 0, 1),
        mk("walk_b", 0, -1),
        mk("walk_l", -1, 0),
        mk("walk_r", 1, 0),
        mk("run_f", 0, 2),
        mk("run_b", 0, -2),
        mk("run_l", -2, 0),
        mk("run_r", 2, 0),
    ])
    .expect("clips")
}

fn nine_point_space() -> BlendSpace2d {
    BlendSpace2d::new([
        BlendPoint2d::new(Clip3dId(0), v2(0, 0)),
        BlendPoint2d::new(Clip3dId(1), v2(0, 1)),
        BlendPoint2d::new(Clip3dId(2), v2(0, -1)),
        BlendPoint2d::new(Clip3dId(3), v2(-1, 0)),
        BlendPoint2d::new(Clip3dId(4), v2(1, 0)),
        BlendPoint2d::new(Clip3dId(5), v2(0, 2)),
        BlendPoint2d::new(Clip3dId(6), v2(0, -2)),
        BlendPoint2d::new(Clip3dId(7), v2(-2, 0)),
        BlendPoint2d::new(Clip3dId(8), v2(2, 0)),
    ])
    .expect("9-point 2D space")
}

#[test]
fn blend_2d_validates_duplicates_and_handles_degenerate_sets() {
    assert!(matches!(
        BlendSpace2d::new([]),
        Err(Skel3dError::InvalidBlendSpace { .. })
    ));
    assert!(matches!(
        BlendSpace2d::new([
            BlendPoint2d::new(Clip3dId(0), v2(1, 2)),
            BlendPoint2d::new(Clip3dId(1), v2(1, 2)),
        ]),
        Err(Skel3dError::InvalidBlendSpace { .. })
    ));

    // Single point always returns weight 1.
    let single = BlendSpace2d::new([BlendPoint2d::new(Clip3dId(0), v2(3, 4))]).expect("single");
    let w = single.weights(v2(-10, 5));
    assert_eq!(w.len(), 1);
    assert_eq!(w[0].weight, Fx::ONE);

    // Collinear points fall back to 1D projection along the line.
    let line = BlendSpace2d::new([
        BlendPoint2d::new(Clip3dId(0), v2(0, 0)),
        BlendPoint2d::new(Clip3dId(1), v2(2, 0)),
        BlendPoint2d::new(Clip3dId(2), v2(4, 0)),
    ])
    .expect("collinear");
    assert!(line.triangles().is_empty());
    let mid = line.weights(Vec2Fx::new(Fx::from_int(3), Fx::from_int(5)));
    assert_eq!(mid.len(), 2);
    assert_eq!(mid[0].clip, Clip3dId(1));
    assert_eq!(mid[1].clip, Clip3dId(2));
    assert_eq!(mid[0].weight, Fx::ratio(1, 2));
    assert_eq!(mid[1].weight, Fx::ratio(1, 2));
}

#[test]
fn blend_2d_triangulates_and_interpolates_direction_and_speed_accurately() {
    let rig = locomotion_2d_rig();
    let space = nine_point_space();
    assert!(!space.triangles().is_empty());

    // Exact recovery at every authored sample point.
    for pt in space.points() {
        let w = space.weights(pt.pos);
        assert_eq!(w.len(), 1, "vertex {:?} should isolate single clip", pt.pos);
        assert_eq!(w[0].clip, pt.clip);
        assert_eq!(w[0].weight, Fx::ONE);
    }

    // Forward-right diagonal (0.5, 0.5) blends walk_f + walk_r without activating opposite directions.
    let diag = space.weights(Vec2Fx::new(Fx::ratio(1, 2), Fx::ratio(1, 2)));
    let sum: i32 = diag.iter().map(|s| s.weight.0).sum();
    assert_eq!(sum, Fx::ONE.0);
    assert!(diag.len() <= 3);
    for s in &diag {
        assert!(
            s.clip != Clip3dId(2)
                && s.clip != Clip3dId(3)
                && s.clip != Clip3dId(6)
                && s.clip != Clip3dId(7),
            "forward-right must not bleed into back or left clips: {diag:?}"
        );
    }

    // Linear reproduction across the entire interior: because clip torso.pos == (x, 0, -y),
    // exact barycentric weights must reproduce (x, 0, -y) everywhere inside the hull!
    for ix in -8i32..=8 {
        for iy in -8i32..=8 {
            if ix.abs() + iy.abs() > 8 {
                continue; // inside the diamond hull |x| + |y| <= 2
            }
            let q = Vec2Fx::new(Fx::ratio(ix, 4), Fx::ratio(iy, 4));
            let w = space.weights(q);
            assert!(!w.is_empty() && w.len() <= 3);
            let total: i32 = w.iter().map(|s| s.weight.0).sum();
            assert_eq!(total, Fx::ONE.0, "weights must sum to 1 at {q:?}");
            let pose = space.sample_at_phase(&rig, q, Fx::ZERO);
            let err_x = (pose.local[1].pos.x - q.x).abs();
            let err_z = (pose.local[1].pos.z + q.y).abs();
            assert!(
                err_x <= Fx::ratio(1, 256) && err_z <= Fx::ratio(1, 256),
                "barycentric pose mismatch at {q:?}: got {:?}",
                pose.local[1].pos
            );
        }
    }

    // Outside hull clamps cleanly to boundary edge/vertex with partition of unity.
    let far_fwd = space.weights(v2(0, 10));
    assert_eq!(far_fwd.len(), 1);
    assert_eq!(far_fwd[0].clip, Clip3dId(5));
    assert_eq!(far_fwd[0].weight, Fx::ONE);

    let far_diag = space.weights(v2(5, 5));
    assert_eq!(far_diag.len(), 2);
    assert_eq!(far_diag[0].weight.add_sat(far_diag[1].weight), Fx::ONE);

    // Polar interface: direction 0 = forward (+Y), +90 deg = right (+X).
    let polar_f = space.weights_polar(Angle::ZERO, Fx::from_int(2));
    assert_eq!(polar_f.len(), 1);
    assert_eq!(polar_f[0].clip, Clip3dId(5));
    let polar_r = space.weights_polar(Angle::QUARTER_TURN, Fx::ONE);
    assert_eq!(polar_r.len(), 1);
    assert_eq!(polar_r[0].clip, Clip3dId(4));

    // Serde round-trip rebuilds identical triangulation.
    let json = serde_json::to_string(&space).expect("serialize");
    let decoded: BlendSpace2d = serde_json::from_str(&json).expect("deserialize");
    assert_eq!(decoded, space);
}
