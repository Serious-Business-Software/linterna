//! Conformance fixtures shared by `skel`'s own tests and later by the importers (contract, rule 30).

use crate::data::{BoneData, Inherit, Local, SkeletonData};
use fixed::Fx;

fn deg(d: i32) -> Fx {
    Fx::from_int(d)
}

fn bone(name: &str, parent: Option<u16>, setup: Local, inherit: Inherit) -> BoneData {
    BoneData {
        name: name.to_string(),
        parent,
        length: Fx::from_int(2),
        setup,
        inherit,
    }
}

/// Two parents under the root, each with one child per inherit mode. `torso` is turned a quarter turn, scaled
/// (2, 3) and its y axis sheared half a turn, so its matrix is `[[0, 3], [2, 0]]` (a reflection); `lean` has
/// its x axis sheared half a turn and scaled 2 (`[[-2, 0], [0, 1]]`). Every child is at (1, 0), turned 90 degrees.
pub fn chain() -> SkeletonData {
    let torso = Local {
        x: Fx::from_int(5),
        y: Fx::from_int(7),
        rotation: deg(90),
        scale_x: Fx::from_int(2),
        scale_y: Fx::from_int(3),
        shear_y: deg(180),
        ..Local::IDENTITY
    };
    let lean = Local {
        x: Fx::from_int(-5),
        scale_x: Fx::from_int(2),
        shear_x: deg(180),
        ..Local::IDENTITY
    };
    let child = Local {
        x: Fx::ONE,
        rotation: deg(90),
        ..Local::IDENTITY
    };
    let modes = [
        ("normal", Inherit::Normal),
        ("only_translation", Inherit::OnlyTranslation),
        ("no_rotation", Inherit::NoRotation),
        ("no_scale", Inherit::NoScale),
    ];
    let mut bones = vec![bone("root", None, Local::IDENTITY, Inherit::Normal)];
    for (parent, setup) in [("torso", torso), ("lean", lean)] {
        let p = bones.len() as u16;
        bones.push(bone(parent, Some(0), setup, Inherit::Normal));
        for (mode, inherit) in modes {
            bones.push(bone(&format!("{parent}_{mode}"), Some(p), child, inherit));
        }
    }
    SkeletonData {
        name: "chain".to_string(),
        bones,
        slots: Vec::new(),
        skins: Vec::new(),
        animations: Vec::new(),
        ik: Vec::new(),
        events: Vec::new(),
        source: None,
        fingerprint: 0,
    }
}
