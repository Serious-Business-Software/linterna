use crate::field::FieldEdited3d;
use crate::types::*;
use field3d::{Field3, FieldEdit3, FieldError3};
use fixed::{Fx, Vec3Fx, WorldPos3};
use game::StateHasher;
use geom3d::Convex3;
use serde::Serialize;
use serde::de::DeserializeOwned;

pub trait Physics3dBackend: Clone + Serialize + DeserializeOwned {
    fn new_world(cfg: Physics3dConfig) -> Self;
    fn config(&self) -> &Physics3dConfig;
    fn step(&mut self) -> Vec<Physics3dEvent>;
    fn add_body(&mut self, def: Body3dDef) -> Body3dId;
    fn remove_body(&mut self, id: Body3dId) -> bool;
    fn add_collider(&mut self, def: Collider3dDef) -> Option<Collider3dId>;
    fn add_joint(&mut self, _def: Joint3dDef) -> Option<Joint3dId> {
        None
    }
    fn remove_joint(&mut self, _id: Joint3dId) -> bool {
        false
    }
    fn body_state(&self, id: Body3dId) -> Option<Body3dState>;
    fn set_body_velocity(&mut self, id: Body3dId, vel: Velocity3) -> bool;
    fn set_kinematic_target(&mut self, id: Body3dId, target: Pose3) -> bool;
    fn body_frame_displacement(&self, id: Body3dId) -> Vec3Fx;
    fn body_frame_poses(&self, _id: Body3dId) -> Option<(Pose3, Pose3)> {
        None
    }
    fn raycast(
        &self,
        origin: WorldPos3,
        dir: Vec3Fx,
        max_dist: Fx,
        filter: CollisionFilter,
    ) -> Option<WorldRayHit3>;
    /// Cast a small bundle of parallel rays in origin order. Equivalent to
    /// individual raycasts, including nearest-hit tie breaking.
    fn raycast_parallel<const N: usize>(
        &self,
        origins: [WorldPos3; N],
        dir: Vec3Fx,
        max_dist: Fx,
        filter: CollisionFilter,
    ) -> [Option<WorldRayHit3>; N] {
        origins.map(|o| self.raycast(o, dir, max_dist, filter))
    }
    fn shape_cast(
        &self,
        shape: &Convex3,
        pose: Pose3,
        delta: Vec3Fx,
        filter: CollisionFilter,
    ) -> Option<WorldCastHit3>;
    /// Adds ground that can be dug, with a static body of its own. It stands where its definition says. `None` if the
    /// backend has no such ground, or if the origin of the world is more than 16,384 metres from its zero point.
    fn add_field(&mut self, _field: Field3, _friction: Fx) -> Option<Body3dId> {
        None
    }
    /// The ground of a body that [`Physics3dBackend::add_field`] made.
    fn field(&self, _body: Body3dId) -> Option<&Field3> {
        None
    }
    /// Digs, fills or paints the ground of a body, and wakes the bodies beside the change.
    fn edit_field(
        &mut self,
        _body: Body3dId,
        _edit: &FieldEdit3,
    ) -> Result<FieldEdited3d, FieldError3> {
        Err(FieldError3::Missing)
    }
    /// How far a shape has to go to get out of ground that can be dug, at most `most`, and not into anything else.
    /// `None` if it does not stand in such ground, and zero if something else is in the way.
    fn field_push_out(
        &self,
        _shape: &Convex3,
        _pose: Pose3,
        _filter: CollisionFilter,
        _most: Fx,
    ) -> Option<Vec3Fx> {
        None
    }
    fn hash_into(&self, hasher: &mut StateHasher);
}
