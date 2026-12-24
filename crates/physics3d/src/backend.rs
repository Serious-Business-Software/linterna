use crate::types::*;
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
    fn shape_cast(
        &self,
        shape: &Convex3,
        pose: Pose3,
        delta: Vec3Fx,
        filter: CollisionFilter,
    ) -> Option<WorldCastHit3>;
    fn hash_into(&self, hasher: &mut StateHasher);
}
