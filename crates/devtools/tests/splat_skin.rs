//! Splats get their bones from the model that they lie on, at rest and whatever the order of its bones.

mod support {
    pub mod arm_glb;
}
use assets3d::{ModelAsset3d, SplatCloudAsset3d, SplatSkin3d};
use devtools::splat_convert::{SplatPlacing, SplatSettings, SplatUp, convert_placed};
use devtools::splat_ply::PlySplat;
use devtools::splat_skin::hang;
use skel3d::{Skeleton3d, SkeletonData3d};
use support::arm_glb::{ARM, Arm, ELBOW};

/// Splats up the middle of the strip as it is drawn at rest, a little before it.
fn column(shift: [f64; 3]) -> SplatCloudAsset3d {
    let one = |i: i16| PlySplat {
        pos: [0.0, f32::from(i) * 0.1 + 0.05 + ARM.root[1], 0.03],
        harmonic: [f32::from(i) * 0.05; 3],
        opacity: 5.0,
        log_size: [-3.0; 3],
        turn: [1.0, 0.0, 0.0, 0.0],
    };
    let set = SplatSettings {
        up: SplatUp::Y,
        ..SplatSettings::default()
    };
    let to = SplatPlacing { turn: 0.0, shift };
    let all: Vec<PlySplat> = (0..30).map(one).collect();
    convert_placed(&all, &set, &to).unwrap().cloud
}

fn model(arm: Arm) -> (Vec<u8>, SkeletonData3d) {
    let (model, _) = ModelAsset3d::from_glb_bytes(&arm.glb()).unwrap();
    (
        model.encode_l3d(),
        SkeletonData3d::from_model(&model).unwrap(),
    )
}

/// The share that a joint has of a splat.
fn share(skin: &SplatSkin3d, splat: usize, joint: usize) -> f64 {
    let s = &skin.splats[splat];
    let rest = 1023 - s.weights.iter().sum::<u16>();
    let weights = [rest, s.weights[0], s.weights[1], s.weights[2]];
    let mine = s
        .joints
        .iter()
        .zip(weights)
        .filter(|(j, _)| usize::from(**j) == joint);
    mine.map(|(_, w)| f64::from(w)).sum::<f64>() / 1023.0
}

/// How high above the lower bone a splat is, from its shade.
fn height(cloud: &SplatCloudAsset3d, splat: usize) -> f64 {
    let shade = f64::from(cloud.splats[splat].color[0]) / 255.0 - 0.5;
    (shade / 0.282_094_79 / 0.05).round() * 0.1 + 0.05
}

#[test]
fn a_splat_goes_with_the_nearest_point_of_the_model() {
    let cloud = column([0.0; 3]);
    let (l3d, rig) = model(ARM);
    let (skin, warning) = hang(&cloud, &l3d).unwrap();
    assert_eq!(warning, None);
    let upper = rig.bones().iter().position(|b| b.name == "upper").unwrap();
    for i in 0..cloud.splats.len() {
        // The weights go from one bone to the other over half a unit to either side of the elbow.
        let wanted = (0.5 + (height(&cloud, i) - f64::from(ELBOW))).clamp(0.0, 1.0);
        let found = share(&skin, i, upper);
        assert!((found - wanted).abs() < 0.03, "{i}: {found} {wanted}");
        assert!((found + share(&skin, i, 1 - upper) - 1.0).abs() < 1e-9);
        let first = share(&skin, i, usize::from(skin.splats[i].joints[0]));
        assert!(first >= 0.499, "the strongest comes first");
    }
}

#[test]
fn the_pose_at_rest_moves_nothing() {
    let (l3d, rig) = model(ARM);
    let (skin, _) = hang(&column([0.0; 3]), &l3d).unwrap();
    let rest = Skeleton3d::new().skin_matrices(&rig);
    assert_eq!(rest.len(), skin.from_rest.len());
    for (m, back) in rest.iter().zip(&skin.from_rest) {
        let back = back.map(|row| row.map(f32::from_bits));
        let p = [0.3f32, 1.2, -0.7];
        let there = back.map(|r| r[0] * p[0] + r[1] * p[1] + r[2] * p[2] + r[3]);
        let fx = |v: f32| fixed::Fx((v * 65_536.0).round() as i32);
        let [x, y, z] = there.map(fx);
        let again = m.apply(fixed::Vec3Fx::new(x, y, z));
        let again = [again.x, again.y, again.z].map(|v| v.0 as f32 / 65_536.0);
        assert!(
            p.iter().zip(again).all(|(a, b)| (a - b).abs() < 1e-3),
            "{again:?}"
        );
    }
    // The file stands 0.5 above its bones' own space, so this was no matrix that does nothing.
    assert!(rest[0].translation.y.0 > 30_000);
}

#[test]
fn a_cloud_that_lies_elsewhere_is_told_of() {
    let (l3d, _) = model(ARM);
    let (_, warning) = hang(&column([5.0, 0.0, 0.0]), &l3d).unwrap();
    let warning = warning.unwrap();
    assert!(
        warning.starts_with("30 of 30 splats lie away from the model"),
        "{warning}"
    );
    assert!(
        warning.contains("[-0.20, 0.50, 0.00] to [0.20, 3.50, 0.00]"),
        "{warning}"
    );
}

#[test]
fn models_that_cannot_move_a_cloud_are_refused_by_what_is_wrong() {
    let cloud = column([0.0; 3]);
    let tries = [
        (Arm { skin: false, ..ARM }, "its model has no skin"),
        (
            Arm {
                squash: [1.0, 0.0, 1.0],
                ..ARM
            },
            "joint \"upper\" of its model is squashed flat",
        ),
        (
            Arm { more: 255, ..ARM },
            "257 bones, and a cloud can follow one of at most 256",
        ),
    ];
    for (arm, wanted) in tries {
        let (model, _) = ModelAsset3d::from_glb_bytes(&arm.glb()).unwrap();
        let found = hang(&cloud, &model.encode_l3d()).unwrap_err().to_string();
        assert!(found.contains(wanted), "{found}");
    }
    assert!(hang(&cloud, b"L3D2 and nothing else").is_err());
    // A joint that is flat but moves nothing is no trouble.
    assert!(hang(&cloud, &model(Arm { more: 3, ..ARM }).0).is_ok());
}
