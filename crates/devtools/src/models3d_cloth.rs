//! Tries on the cloth of a packed model as a game will (cloth contract, CLO-29 and CLO-36).

use anyhow::{Result, bail};
use assets3d::{BodyRules3d, ClothRules3d, L3dSimBundle};
use skel3d::{Bone3dId, ClothRig3d, Skel3dError, SkeletonData3d};

/// An error with the name of the joint if a game could not make a rig of the cloth in `l3d`, and else a warning for each row
/// that is pinned inside a collider.
pub fn try_cloth(l3d: &[u8]) -> Result<Vec<String>> {
    let cloth = ClothRules3d::decode(l3d)?;
    if cloth.is_empty() {
        return Ok(Vec::new());
    }
    let rig = SkeletonData3d::from_sim(&L3dSimBundle::decode(l3d)?)?;
    let name = |bone: Bone3dId| {
        let bone = rig.bones().get(usize::from(bone.0));
        bone.map_or("", |b| b.name.as_str())
    };
    // Neither the errors nor the pins depend on the tick rate, which only the game knows.
    let made = match ClothRig3d::from_rules(&rig, 60, &cloth, &BodyRules3d::decode(l3d)?) {
        Ok(made) => made,
        Err(Skel3dError::BadJoint { bone, problem }) => {
            bail!("joint {:?} {problem}", name(bone))
        }
        Err(other) => return Err(other.into()),
    };
    let mut pins = made.pins_in_colliders(&rig);
    // A bone can have several colliders.
    pins.dedup();
    let warning = |(pin, over): (Bone3dId, Bone3dId)| {
        format!(
            "the row of cloth at {:?} is pinned inside the collider on {:?} at rest, counting the cloth's radius, and may hang badly",
            name(pin),
            name(over)
        )
    };
    Ok(pins.into_iter().map(warning).collect())
}
