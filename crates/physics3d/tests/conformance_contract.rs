use fixed::{Fx, QuatFx, Vec3Fx, WorldPos3};
use game::StateHasher;
use geom3d::Convex3;
use physics3d::{
    Body3dDef, Body3dId, Body3dState, BodyKind3d, Collider3dDef, Collider3dId, CollisionFilter,
    Physics3dBackend, Physics3dConfig, Physics3dEvent, Pose3, Velocity3, WorldCastHit3,
    WorldRayHit3, conformance,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Serialize, Deserialize)]
struct MockWorld {
    cfg: Physics3dConfig,
    ticks: u32,
    next_id: u64,
    bodies: BTreeMap<Body3dId, (BodyKind3d, Pose3, Velocity3, bool)>,
}

impl Physics3dBackend for MockWorld {
    fn new_world(cfg: Physics3dConfig) -> Self {
        Self {
            cfg,
            ticks: 0,
            next_id: 1,
            bodies: BTreeMap::new(),
        }
    }

    fn config(&self) -> &Physics3dConfig {
        &self.cfg
    }

    fn step(&mut self) -> Vec<Physics3dEvent> {
        self.ticks += 1;
        if self.ticks >= 200 {
            for (kind, _, _, sleeping) in self.bodies.values_mut() {
                if matches!(
                    kind,
                    BodyKind3d::Dynamic {
                        can_sleep: true,
                        ..
                    }
                ) {
                    *sleeping = true;
                }
            }
        }
        Vec::new()
    }

    fn add_body(&mut self, def: Body3dDef) -> Body3dId {
        let id = Body3dId(self.next_id);
        self.next_id += 1;
        self.bodies
            .insert(id, (def.kind, def.pose, def.velocity, false));
        id
    }

    fn remove_body(&mut self, id: Body3dId) -> bool {
        self.bodies.remove(&id).is_some()
    }

    fn add_collider(&mut self, def: Collider3dDef) -> Option<Collider3dId> {
        self.bodies
            .contains_key(&def.body)
            .then_some(Collider3dId(def.body.0))
    }

    fn body_state(&self, id: Body3dId) -> Option<Body3dState> {
        self.bodies
            .get(&id)
            .map(|&(_, pose, velocity, sleeping)| Body3dState {
                pose,
                velocity,
                sleeping,
            })
    }

    fn set_body_velocity(&mut self, id: Body3dId, vel: Velocity3) -> bool {
        self.bodies.get_mut(&id).is_some_and(|b| {
            b.2 = vel;
            true
        })
    }

    fn set_kinematic_target(&mut self, id: Body3dId, target: Pose3) -> bool {
        self.bodies.get_mut(&id).is_some_and(|b| {
            b.1 = target;
            true
        })
    }

    fn body_frame_displacement(&self, _id: Body3dId) -> Vec3Fx {
        Vec3Fx::ZERO
    }

    fn raycast(
        &self,
        _origin: WorldPos3,
        _dir: Vec3Fx,
        _max_dist: Fx,
        _filter: CollisionFilter,
    ) -> Option<WorldRayHit3> {
        None
    }

    fn shape_cast(
        &self,
        _shape: &Convex3,
        _pose: Pose3,
        _delta: Vec3Fx,
        _filter: CollisionFilter,
    ) -> Option<WorldCastHit3> {
        None
    }

    fn hash_into(&self, hasher: &mut StateHasher) {
        hasher.write_u32(self.ticks);
        hasher.write_u32(self.bodies.len() as u32);
        for (id, (_, pose, _, sleeping)) in &self.bodies {
            hasher.write_u32(id.0 as u32);
            hasher.write_fx(pose.position.local[1]);
            hasher.write_u32(u32::from(*sleeping));
        }
    }
}

#[test]
fn conformance_suite_exercises_stack_checkpoint_and_sleep_contracts() {
    let top_y = conformance::run_three_box_stack_ticks::<MockWorld>(180);
    assert_eq!(top_y, Fx::ratio(5, 2));

    let (full, restored) = conformance::verify_three_box_stack_checkpoint::<MockWorld>(120, 300);
    assert_eq!(full, restored);

    let mut hasher = StateHasher::new();
    conformance::verify_sleeping_pile_settles::<MockWorld>(&mut hasher);

    let mut w = MockWorld::new_world(Physics3dConfig::standard(60, WorldPos3::ORIGIN));
    let ids = conformance::spawn_three_box_stack(&mut w);
    assert_eq!(ids.len(), 3);
    assert_eq!(
        w.body_state(ids[0]).unwrap().pose.rotation,
        QuatFx::IDENTITY
    );
}
