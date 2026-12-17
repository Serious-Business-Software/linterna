//! Conformance fixtures shared by `skel`'s own tests and later by the importers (contract, rule 30). Each is a
//! `.skel.json` file under `conformance/data/`, hand-designed for this project and loaded unbound.

use crate::data::SkeletonData;

pub mod goldens;
mod puppet;

pub use puppet::{AIM, FLIP, HURT, IDLE, Puppet, PuppetState, WALK, hero};

/// Reads a fixture; the files are part of this crate, so a failure is a bug in them.
fn load(text: &str) -> SkeletonData {
    match SkeletonData::from_json(text, &|_| true) {
        Ok(data) => data,
        Err(e) => panic!("conformance fixture does not load: {e}"),
    }
}

/// Two parents under the root, each with one child per inherit mode. `torso` is turned a quarter turn, scaled
/// (2, 3) and its y axis sheared half a turn, so its matrix is `[[0, 3], [2, 0]]` (a reflection); `lean` has
/// its x axis sheared half a turn and scaled 2 (`[[-2, 0], [0, 1]]`). Every child is at (1, 0), turned 90 degrees.
pub fn chain() -> SkeletonData {
    load(include_str!("data/chain.skel.json"))
}

/// A two-bone leg (`thigh`, `shin`) with a weighted mesh across both, a plain mesh with a deform, a region, a
/// bounding box and a point; `bend` turns the shin 90 degrees over one second.
pub fn weighted() -> SkeletonData {
    load(include_str!("data/weighted.skel.json"))
}

/// A two-bone arm (`upper`, `lower`) reaching for `target` (IK `reach`), and a one-bone `pointer` aiming at `aim`
/// (IK `point`); `move` moves the target and `relax` keys the mix and the bend.
pub fn ik_arm() -> SkeletonData {
    load(include_str!("data/ik_arm.skel.json"))
}

/// A small character: `walk` (legs, a Bezier hip bob and `step` events), `aim` (arm and torso, for an upper
/// track), `hurt` (an attachment swap, a colour flash, a draw-order change and an `ouch` event) and `idle`
/// (stepped keys), with an `armor` skin.
pub fn layered() -> SkeletonData {
    load(include_str!("data/layered.skel.json"))
}
