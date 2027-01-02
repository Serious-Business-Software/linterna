use crate::types::*;
use fixed::{Aabb3, Affine3, Fx, QuatFx, Vec3Fx};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct BodyRecord {
    pub(crate) kind: BodyKind3d,
    pub(crate) pose: Pose3,
    pub(crate) prev_pose: Pose3,
    pub(crate) velocity: Velocity3,
    pub(crate) sleeping: bool,
    pub(crate) colliders: Vec<Collider3dId>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ColliderRecord {
    pub(crate) def: Collider3dDef,
    #[serde(with = "crate::serde_state::aabb_serde")]
    pub(crate) world_aabb: Aabb3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContactPoint3 {
    #[serde(with = "game::serde_vec3")]
    pub point: Vec3Fx,
    #[serde(with = "crate::types::serde_fx")]
    pub depth: Fx,
    #[serde(with = "crate::types::serde_fx")]
    pub normal_impulse: Fx,
    #[serde(with = "crate::serde_state::fx2_serde")]
    pub tangent_impulse: [Fx; 2],
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifold3 {
    pub a: Collider3dId,
    pub b: Collider3dId,
    pub body_a: Body3dId,
    pub body_b: Body3dId,
    #[serde(with = "game::serde_vec3")]
    pub normal: Vec3Fx,
    #[serde(with = "crate::types::serde_fx")]
    pub friction: Fx,
    #[serde(with = "crate::types::serde_fx")]
    pub restitution: Fx,
    pub is_sensor: bool,
    pub points: Vec<ContactPoint3>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct JointRecord {
    pub(crate) def: Joint3dDef,
    #[serde(with = "game::serde_quat")]
    pub(crate) rest_rot: QuatFx,
    #[serde(with = "game::serde_vec3")]
    pub(crate) axis_a: Vec3Fx,
    #[serde(with = "game::serde_vec3")]
    pub(crate) axis_b: Vec3Fx,
    #[serde(with = "game::serde_vec3")]
    pub(crate) perp_a: Vec3Fx,
    #[serde(with = "game::serde_vec3")]
    pub(crate) perp_b: Vec3Fx,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FixedPhysics3d {
    #[serde(skip)]
    pub(crate) query_index: crate::query_index::QueryIndex,
    pub(crate) cfg: Physics3dConfig,
    pub(crate) next_body: u64,
    pub(crate) next_collider: u64,
    pub(crate) next_joint: u64,
    pub(crate) bodies: BTreeMap<Body3dId, BodyRecord>,
    pub(crate) colliders: BTreeMap<Collider3dId, ColliderRecord>,
    #[serde(with = "crate::serde_state::manifolds_serde")]
    pub(crate) manifolds: BTreeMap<(Collider3dId, Collider3dId), Manifold3>,
    /// Left out of a save when there are none, as in every world without ground that can be dug.
    #[serde(default, with = "crate::serde_state::more_sets_serde")]
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) more_sets: crate::field_sets::MoreSets,
    #[serde(with = "crate::serde_state::joints_serde")]
    pub(crate) joints: BTreeMap<Joint3dId, JointRecord>,
    pub(crate) sleep_ticks: BTreeMap<Body3dId, u32>,
    pub(crate) active_sensors: BTreeSet<(Collider3dId, Collider3dId)>,
}

impl FixedPhysics3d {
    pub fn new(cfg: Physics3dConfig) -> Self {
        assert!(cfg.validate().is_ok(), "invalid Physics3dConfig");
        Self {
            cfg,
            next_body: 1,
            query_index: Default::default(),
            next_collider: 1,
            next_joint: 1,
            bodies: BTreeMap::new(),
            colliders: BTreeMap::new(),
            manifolds: BTreeMap::new(),
            more_sets: BTreeMap::new(),
            joints: BTreeMap::new(),
            sleep_ticks: BTreeMap::new(),
            active_sensors: BTreeSet::new(),
        }
    }

    pub fn config(&self) -> &Physics3dConfig {
        &self.cfg
    }

    pub fn manifolds(&self) -> &BTreeMap<(Collider3dId, Collider3dId), Manifold3> {
        &self.manifolds
    }

    pub fn add_body(&mut self, mut def: Body3dDef) -> Body3dId {
        def.pose.position = def.pose.position.rebase();
        let id = Body3dId(self.next_body);
        self.next_body += 1;
        self.bodies.insert(
            id,
            BodyRecord {
                kind: def.kind,
                pose: def.pose,
                prev_pose: def.pose,
                velocity: def.velocity,
                sleeping: false,
                colliders: Vec::new(),
            },
        );
        id
    }

    pub fn remove_body(&mut self, id: Body3dId) -> bool {
        let Some(rec) = self.bodies.remove(&id) else {
            return false;
        };
        self.query_index.clear();
        self.sleep_ticks.remove(&id);
        let pad = Vec3Fx::splat(self.cfg.contact_slop.max(Fx::ratio(1, 64)));
        let mut wake = Vec::new();
        let mut bounds = Vec::with_capacity(rec.colliders.len());
        let mut envelope: Option<Aabb3> = None;
        for cid in &rec.colliders {
            if let Some(removed) = self.colliders.remove(cid) {
                let expanded = Aabb3 {
                    min: removed.world_aabb.min.sub_sat(pad),
                    max: removed.world_aabb.max.add_sat(pad),
                };
                // Previously each removal could see later shapes on this body.
                // Preserve that wake entry because sleep counters are serialized.
                if envelope.is_some_and(|area| area.overlaps(removed.world_aabb))
                    && bounds.iter().any(|&b| removed.world_aabb.overlaps(b))
                {
                    wake.push(id);
                }
                envelope = Some(envelope.map_or(expanded, |area| area.union(expanded)));
                bounds.push(expanded);
            }
        }
        if let Some(area) = envelope {
            // Visit the world once. Gaps between the parts of a compound
            // body must not wake sleeping neighbors inside the envelope.
            for c in self.colliders.values() {
                if c.world_aabb.overlaps(area)
                    && (bounds.len() == 1 || bounds.iter().any(|&b| c.world_aabb.overlaps(b)))
                {
                    wake.push(c.def.body);
                }
            }
        }
        if !rec.colliders.is_empty() {
            // Collider IDs are appended in increasing order by add_collider.
            let removed = |cid| rec.colliders.binary_search(&cid).is_ok();
            self.manifolds.retain(|&(a, b), m| {
                if removed(a) || removed(b) {
                    wake.extend([m.body_a, m.body_b]);
                    false
                } else {
                    true
                }
            });
            self.more_sets
                .retain(|&(a, b, _), _| !removed(a) && !removed(b));
            self.active_sensors
                .retain(|&(a, b)| !removed(a) && !removed(b));
        }
        self.joints.retain(|_, j| {
            let rm = j.def.body_a == id || j.def.body_b == id;
            if rm {
                wake.push(j.def.body_a);
                wake.push(j.def.body_b);
            }
            !rm
        });
        for wid in wake {
            if let Some(wb) = self.bodies.get_mut(&wid) {
                wb.sleeping = false;
            }
            self.sleep_ticks.insert(wid, 0);
        }
        true
    }

    pub fn add_joint(&mut self, def: Joint3dDef) -> Option<Joint3dId> {
        if def.body_a == def.body_b {
            return None;
        }
        let (ba, bb) = (self.bodies.get(&def.body_a)?, self.bodies.get(&def.body_b)?);
        let raw_axis = match def.kind {
            JointKind3d::Hinge { axis, .. } | JointKind3d::Slider { axis, .. } => {
                let u = axis.normalize_or_zero();
                if u == Vec3Fx::ZERO {
                    return None;
                }
                u
            }
            JointKind3d::Ball | JointKind3d::Fixed => Vec3Fx::Y,
        };
        let rest_rot = ba.pose.rotation.conjugate().mul(bb.pose.rotation);
        let ref_v = if raw_axis.y.abs() < Fx::ratio(9, 10) {
            Vec3Fx::Y
        } else {
            Vec3Fx::X
        };
        let perp_a = raw_axis.cross(ref_v).normalize_or_zero();
        let rec = JointRecord {
            def,
            rest_rot,
            axis_a: raw_axis,
            axis_b: rest_rot.conjugate().rotate(raw_axis),
            perp_a,
            perp_b: rest_rot.conjugate().rotate(perp_a),
        };
        let id = Joint3dId(self.next_joint);
        self.next_joint += 1;
        self.joints.insert(id, rec);
        for bid in [def.body_a, def.body_b] {
            if let Some(b) = self.bodies.get_mut(&bid) {
                b.sleeping = false;
            }
            self.sleep_ticks.insert(bid, 0);
        }
        Some(id)
    }

    pub fn remove_joint(&mut self, id: Joint3dId) -> bool {
        let Some(j) = self.joints.remove(&id) else {
            return false;
        };
        for bid in [j.def.body_a, j.def.body_b] {
            if let Some(b) = self.bodies.get_mut(&bid) {
                b.sleeping = false;
            }
            self.sleep_ticks.insert(bid, 0);
        }
        true
    }

    /// `None` if there is no such body, or for ground that can be dug anywhere but on a static body of its own at the
    /// zero point of the world.
    pub fn add_collider(&mut self, def: Collider3dDef) -> Option<Collider3dId> {
        if !self.may_hold(&def) {
            return None;
        }
        let (pos, rot) = self.collider_pose(&self.bodies.get(&def.body)?.pose, &def);
        let world_aabb = shape_bounds(&def.shape, pos, rot);
        let cid = Collider3dId(self.next_collider);
        self.next_collider += 1;
        self.query_index.clear();
        self.bodies.get_mut(&def.body)?.colliders.push(cid);
        self.colliders
            .insert(cid, ColliderRecord { def, world_aabb });
        Some(cid)
    }

    pub fn body_state(&self, id: Body3dId) -> Option<Body3dState> {
        self.bodies.get(&id).map(|b| Body3dState {
            pose: b.pose,
            velocity: b.velocity,
            sleeping: b.sleeping,
        })
    }

    pub fn set_body_velocity(&mut self, id: Body3dId, vel: Velocity3) -> bool {
        let Some(b) = self.bodies.get_mut(&id) else {
            return false;
        };
        b.velocity = vel;
        b.sleeping = false;
        true
    }

    /// `false` if there is no such body, or if it is ground that can be dug, which cannot move.
    pub fn set_kinematic_target(&mut self, id: Body3dId, target: Pose3) -> bool {
        if self.field(id).is_some() {
            return false;
        }
        let Some(b) = self.bodies.get_mut(&id) else {
            return false;
        };
        b.prev_pose = b.pose;
        b.pose = Pose3 {
            position: target.position.rebase(),
            rotation: target.rotation,
        };
        b.sleeping = false;
        let cids = b.colliders.clone();
        self.query_index.clear();
        let pose = b.pose;
        for cid in cids {
            if let Some(c) = self.colliders.get_mut(&cid) {
                let pos = self
                    .cfg
                    .origin
                    .delta_to(pose.position)
                    .add_sat(pose.rotation.rotate(c.def.local_pos));
                c.world_aabb = shape_bounds(&c.def.shape, pos, pose.rotation.mul(c.def.local_rot));
            }
        }
        true
    }

    pub fn body_frame_displacement(&self, id: Body3dId) -> Vec3Fx {
        self.bodies.get(&id).map_or(Vec3Fx::ZERO, |b| {
            b.prev_pose.position.delta_to(b.pose.position)
        })
    }

    pub fn body_frame_poses(&self, id: Body3dId) -> Option<(Pose3, Pose3)> {
        self.bodies.get(&id).map(|b| (b.prev_pose, b.pose))
    }

    // Many scenes are inserted in spatial runs. Keep two enclosing boxes:
    // the current run and everything before it. Every new collider has to
    // miss both, so a successful pass proves there is no possible pair.
    // Start a new run when X wraps. Unordered or touching bounds fall back
    // to the full grid as soon as either envelope overlaps.
    fn separated_runs(&self) -> bool {
        let mut bounds = self.colliders.values().map(|c| c.world_aabb);
        let Some(mut run) = bounds.next() else {
            return true;
        };
        let mut previous: Option<Aabb3> = None;
        for next in bounds {
            if previous.is_some_and(|b| b.overlaps(next)) {
                return false;
            }
            if next.min.x > run.max.x {
                run = run.union(next);
            } else {
                if run.overlaps(next) {
                    return false;
                }
                previous = Some(previous.map_or(run, |b| b.union(run)));
                run = next;
            }
        }
        true
    }

    pub fn broadphase_pairs(&self) -> Vec<(Collider3dId, Collider3dId)> {
        // Every eligible pair needs a dynamic body or a sensor. In a
        // scenery-only world even building the grid would be wasted work.
        if !self
            .bodies
            .values()
            .any(|b| matches!(b.kind, BodyKind3d::Dynamic { .. }))
            && !self.colliders.values().any(|c| c.def.is_sensor)
        {
            return Vec::new();
        }
        if self.separated_runs() {
            return Vec::new();
        }
        let mut pairs: BTreeSet<(Collider3dId, Collider3dId)> = BTreeSet::new();
        let mut try_pair = |x: Collider3dId, y: Collider3dId| {
            let (a, b) = if x < y { (x, y) } else { (y, x) };
            if a == b {
                return;
            }
            let (ca, cb) = (&self.colliders[&a], &self.colliders[&b]);
            if ca.def.body == cb.def.body
                || !ca.def.filter.allows(cb.def.filter)
                || !ca.world_aabb.overlaps(cb.world_aabb)
            {
                return;
            }
            let (ba, bb) = (&self.bodies[&ca.def.body], &self.bodies[&cb.def.body]);
            let any_dyn = matches!(ba.kind, BodyKind3d::Dynamic { .. })
                || matches!(bb.kind, BodyKind3d::Dynamic { .. });
            if any_dyn || ca.def.is_sensor || cb.def.is_sensor {
                pairs.insert((a, b));
            }
        };
        // Sparse X intervals make the sorted sweep cheaper than grid
        // construction even for large worlds. Bound speculative work when
        // many intervals overlap. The grid can revisit an accepted pair
        // because try_pair only inserts canonical IDs into a set.
        'sweep: {
            let mut budget = self.colliders.len().saturating_mul(32).max(256 * 255 / 2);
            let mut spans: Vec<_> = self
                .colliders
                .iter()
                .map(|(&id, c)| (c.world_aabb, id))
                .collect();
            spans.sort_unstable_by_key(|s| s.0.min.x);
            for (i, &(bounds, id)) in spans.iter().enumerate() {
                for &(next, other) in &spans[i + 1..] {
                    if next.min.x > bounds.max.x {
                        break;
                    }
                    if budget == 0 {
                        break 'sweep;
                    }
                    budget -= 1;
                    if bounds.overlaps(next) {
                        try_pair(id, other);
                    }
                }
            }
            return pairs.into_iter().collect();
        }
        let cell_raw = i64::from(Fx::from_int(4).0);
        let mut grid: BTreeMap<[i32; 3], Vec<Collider3dId>> = BTreeMap::new();
        let mut large: Vec<Collider3dId> = Vec::new();
        for (&cid, cr) in &self.colliders {
            let b = cr.world_aabb;
            let min_c =
                [b.min.x, b.min.y, b.min.z].map(|v| i64::from(v.0).div_euclid(cell_raw) as i32);
            let max_c =
                [b.max.x, b.max.y, b.max.z].map(|v| i64::from(v.0).div_euclid(cell_raw) as i32);
            let span: i64 = (0..3)
                .map(|i| i64::from(max_c[i]) - i64::from(min_c[i]) + 1)
                .product();
            if span > 64 {
                large.push(cid);
                continue;
            }
            for cx in min_c[0]..=max_c[0] {
                for cy in min_c[1]..=max_c[1] {
                    for cz in min_c[2]..=max_c[2] {
                        grid.entry([cx, cy, cz]).or_default().push(cid);
                    }
                }
            }
        }
        for bucket in grid.values() {
            for i in 0..bucket.len() {
                for j in (i + 1)..bucket.len() {
                    try_pair(bucket[i], bucket[j]);
                }
            }
        }
        for &lc in &large {
            for &cid in self.colliders.keys() {
                try_pair(lc, cid);
            }
        }
        pairs.into_iter().collect()
    }

    pub(crate) fn collider_pose(&self, bp: &Pose3, def: &Collider3dDef) -> (Vec3Fx, QuatFx) {
        (
            self.cfg
                .origin
                .delta_to(bp.position)
                .add_sat(bp.rotation.rotate(def.local_pos)),
            bp.rotation.mul(def.local_rot),
        )
    }
}

pub(crate) fn shape_bounds(s: &ColliderShape3d, pos: Vec3Fx, rot: QuatFx) -> Aabb3 {
    let local = match s {
        ColliderShape3d::Convex(c) => c.local_aabb(),
        ColliderShape3d::TriMesh(m) => m.bounds(),
        ColliderShape3d::HeightField(h) => h.bounds(),
        ColliderShape3d::Field(f) => f.bounds(),
    };
    if rot == QuatFx::IDENTITY
        && local.min.x <= local.max.x
        && local.min.y <= local.max.y
        && local.min.z <= local.max.z
    {
        // Identity columns have one unit coefficient each. Preserve the
        // affine path's endpoint ordering and final saturating translation.
        return Aabb3 {
            min: local.min.add_sat(pos),
            max: local.max.add_sat(pos),
        };
    }
    local.transformed_bounds(Affine3::from_trs(pos, rot, Vec3Fx::ONE))
}
