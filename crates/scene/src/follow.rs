//! Scene nodes that follow skeleton bones (skeletal animation contract, rule 25), behind the `skel` feature:
//! swords, hats or particles that move with a character.

use crate::{NodeId, Position, Scene, SceneError, Transform};
use fixed::Vec2Fx;
use skel::{BoneId, Pose};

impl Scene {
    /// Sets `node`'s local transform to bone `bone` of `pose`, for a skeleton placed at `at` (a world position for
    /// a root node, or an offset from the node's parent). The position is `at` moved by the bone's translation, the
    /// rotation is the bone's [`fixed::Affine::rotation`] and the scale its [`fixed::Affine::scale`], where a
    /// reflection is a negative y scale, so the node is mirrored rather than turned round. A [`Transform`] cannot
    /// hold shear, so a sheared bone's shear is dropped: the node keeps the bone's x axis exactly and takes a y axis
    /// at right angles to it, with the length that keeps the bone's area. Call it each tick after the skeleton
    /// updates; an unknown bone places the node at `at` unturned.
    pub fn follow_bone(
        &mut self,
        node: NodeId,
        pose: &Pose,
        bone: BoneId,
        at: Position,
    ) -> Result<(), SceneError> {
        let m = pose.bone(bone);
        let transform = Transform {
            position: at,
            rotation: m.rotation(),
            scale: m.scale(),
        };
        self.node_mut(node)?.transform = transform.translated(Vec2Fx::new(m.tx, m.ty));
        Ok(())
    }
}
