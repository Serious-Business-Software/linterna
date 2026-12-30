//! A cloud of splats can hang on a skeleton of up to 256 bones, which is as many as its file can number.

mod support {
    pub mod arm_glb;
}
use assets3d::{ModelAsset3d, SplatCloudAsset3d, SplatExtras3d, SplatSkin3d};
use devtools::splat_convert::{SplatPlacing, SplatSettings, SplatUp, convert_placed};
use devtools::splat_ply::PlySplat;
use devtools::splat_skin::hang;
use support::arm_glb::{ARM, Arm};

fn cloud() -> SplatCloudAsset3d {
    let one = |i: i16| PlySplat {
        pos: [0.0, f32::from(i) * 0.1 + 0.55, 0.03],
        harmonic: [0.0; 3],
        opacity: 5.0,
        log_size: [-3.0; 3],
        turn: [1.0, 0.0, 0.0, 0.0],
    };
    let set = SplatSettings {
        up: SplatUp::Y,
        ..SplatSettings::default()
    };
    let to = SplatPlacing {
        turn: 0.0,
        shift: [0.0; 3],
    };
    let all: Vec<PlySplat> = (0..30).map(one).collect();
    convert_placed(&all, &set, &to).unwrap().cloud
}

#[test]
fn a_cloud_hangs_on_65_and_on_256_bones() {
    let cloud = cloud();
    for bones in [65usize, 256] {
        let arm = Arm {
            more: bones - 2,
            ..ARM
        };
        let (model, _) = ModelAsset3d::from_glb_bytes(&arm.glb()).unwrap();
        let (skin, warning) = hang(&cloud, &model.encode_l3d()).unwrap();
        assert_eq!((skin.from_rest.len(), warning), (bones, None));
        let extras = SplatExtras3d {
            skin: Some(skin.clone()),
            ..SplatExtras3d::default()
        };
        let bytes = cloud.encode_with(&extras).unwrap();
        assert_eq!(SplatSkin3d::decode(&bytes, 30).unwrap(), Some(skin));
    }
}
