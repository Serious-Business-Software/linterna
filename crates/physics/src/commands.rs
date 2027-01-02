use crate::config::{require, within_length};
use crate::keyed::is_keyed;
use crate::*;
use std::collections::{BTreeMap, BTreeSet};

/// Backend-independent topology at a committed boundary.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommandState {
    pub(crate) tick: u64,
    pub(crate) high_water: [u64; 3],
    pub(crate) bodies: BTreeMap<BodyId, BodyDef>,
    pub(crate) colliders: BTreeMap<ColliderId, ColliderDef>,
    pub(crate) joints: BTreeMap<JointId, JointDef>,
    pub(crate) parked: BTreeSet<BodyId>,
}

pub struct PreparedBatch {
    pub state: CommandState,
    pub regular: Vec<PhysicsCommand>,
    pub characters: Vec<CharacterMove>,
}

impl CommandState {
    /// Whether a body is parked (shapes and maps contract, fixed rule 12).
    pub fn is_parked(&self, id: BodyId) -> bool {
        self.parked.contains(&id)
    }

    pub fn tick(&self) -> u64 {
        self.tick
    }

    /// Body, collider, and joint high-water marks, in that order.
    pub fn high_water(&self) -> [u64; 3] {
        self.high_water
    }

    pub fn body(&self, id: BodyId) -> Option<&BodyDef> {
        self.bodies.get(&id)
    }

    pub fn collider(&self, id: ColliderId) -> Option<&ColliderDef> {
        self.colliders.get(&id)
    }

    /// The committed tile occupancy of a tile map collider, ready for contacts and casts.
    pub fn tile_collider(&self, id: ColliderId) -> Option<TileMapCollider<'_>> {
        TileMapCollider::from_shape(&self.collider(id)?.shape)
    }

    pub fn joint(&self, id: JointId) -> Option<&JointDef> {
        self.joints.get(&id)
    }

    /// Record the pose that actually committed, including any shortened path.
    pub fn commit_pose(
        &mut self,
        config: &PhysicsConfig,
        id: BodyId,
        pose: Pose,
    ) -> Result<(), PhysicsError> {
        let canonical = config.validate_pose(pose)?;
        self.bodies
            .get_mut(&id)
            .ok_or(PhysicsError::MissingBody(id))?
            .pose = canonical;
        Ok(())
    }

    /// A backend publishes the staged topology only after its entire tick succeeds.
    pub fn stage(
        &self,
        config: &PhysicsConfig,
        commands: &[PhysicsCommand],
    ) -> Result<PreparedBatch, PhysicsError> {
        let config = &config.validate()?;
        require(
            commands.len() <= config.limits.max_commands as usize,
            "commands per tick",
        )?;
        // A single removal is cheaper as a scan. Multiple removals should
        // not each traverse the full collider table. Include planned inserts
        // and check live ownership during removal for reused keyed IDs.
        let ownership = if commands
            .iter()
            .filter(|c| matches!(c, PhysicsCommand::RemoveBody(_)))
            .nth(1)
            .is_some()
        {
            let mut owners: Vec<_> = self
                .colliders
                .iter()
                .map(|(&id, def)| (def.body, id))
                .collect();
            owners.extend(commands.iter().filter_map(|c| match c {
                PhysicsCommand::InsertCollider(id, def) => Some((def.body, *id)),
                _ => None,
            }));
            owners.sort_unstable();
            owners.dedup();
            Some(owners)
        } else {
            None
        };
        let mut staged = self.clone();
        let mut regular = Vec::with_capacity(commands.len());
        let mut characters = Vec::new();
        let mut targets = BTreeSet::new();
        for command in commands {
            match command {
                PhysicsCommand::MoveCharacter(request) => characters.push(*request),
                other => {
                    let mut canonical = other.clone();
                    staged.apply(config, &mut canonical, ownership.as_deref())?;
                    if let PhysicsCommand::SetKinematicTarget(id, _) = canonical {
                        targets.insert(id);
                    }
                    regular.push(canonical);
                }
            }
        }
        staged.check_park_joints(&self.parked)?;
        characters.sort_unstable_by_key(|request| request.collider);
        for request in &characters {
            let owner = staged.validate_character(config, request)?;
            if !targets.insert(owner) {
                return Err(PhysicsError::InvalidCommand(
                    "conflicting kinematic targets",
                ));
            }
        }
        staged.tick = self
            .tick
            .checked_add(1)
            .ok_or(PhysicsError::LimitExceeded("tick"))?;
        Ok(PreparedBatch {
            state: staged,
            regular,
            characters,
        })
    }

    fn apply(
        &mut self,
        config: &PhysicsConfig,
        command: &mut PhysicsCommand,
        ownership: Option<&[(BodyId, ColliderId)]>,
    ) -> Result<(), PhysicsError> {
        use PhysicsCommand::*;
        match command {
            InsertBody(id, def) => {
                *def = config.validate_body(*def)?;
                reserve(
                    &mut self.high_water[0],
                    id.0,
                    self.bodies.contains_key(id),
                    self.bodies.len(),
                    config.limits.max_bodies,
                )?;
                self.bodies.insert(*id, *def);
            }
            InsertCollider(id, def) => {
                self.require_unparked(def.body)?;
                let owner = self
                    .body(def.body)
                    .ok_or(PhysicsError::MissingBody(def.body))?;
                config.validate_collider(def, *owner)?;
                reserve(
                    &mut self.high_water[1],
                    id.0,
                    self.colliders.contains_key(id),
                    self.colliders.len(),
                    config.limits.max_colliders,
                )?;
                self.colliders.insert(*id, def.clone());
            }
            InsertJoint(id, def) => {
                for body in def.bodies {
                    self.body(body).ok_or(PhysicsError::MissingBody(body))?;
                    self.require_unparked(body)?;
                }
                config.validate_joint(def)?;
                invalid_if(
                    is_keyed(id.0) || def.bodies.iter().any(|body| is_keyed(body.0)),
                    "keyed joint",
                )?;
                reserve(
                    &mut self.high_water[2],
                    id.0,
                    false,
                    self.joints.len(),
                    config.limits.max_joints,
                )?;
                self.joints.insert(*id, *def);
            }
            RemoveBody(id) => {
                self.bodies
                    .remove(id)
                    .ok_or(PhysicsError::MissingBody(*id))?;
                if let Some(owners) = ownership {
                    let start = owners.partition_point(|&(body, _)| body < *id);
                    for &(body, collider) in &owners[start..] {
                        if body != *id {
                            break;
                        }
                        if self.collider(collider).is_some_and(|def| def.body == *id) {
                            self.colliders.remove(&collider);
                        }
                    }
                } else {
                    self.colliders.retain(|_, def| def.body != *id);
                }
                self.joints.retain(|_, def| !def.bodies.contains(id));
                self.parked.remove(id);
            }
            RemoveCollider(id) => {
                self.colliders
                    .remove(id)
                    .ok_or(PhysicsError::MissingCollider(*id))?;
            }
            RemoveJoint(id) => {
                self.joints
                    .remove(id)
                    .ok_or(PhysicsError::MissingJoint(*id))?;
            }
            SetFilter(id, filter) => {
                self.require_unparked_collider(*id)?;
                self.colliders
                    .get_mut(id)
                    .ok_or(PhysicsError::MissingCollider(*id))?
                    .filter = *filter;
            }
            EditTiles(id, edits) => {
                self.require_unparked_collider(*id)?;
                let collider = self
                    .colliders
                    .get_mut(id)
                    .ok_or(PhysicsError::MissingCollider(*id))?;
                if let ColliderShape::TileMap { bounds, solid } = &mut collider.shape {
                    edit_tiles(config, *bounds, solid, edits)?;
                } else {
                    return Err(PhysicsError::InvalidCommand("edit non-tile collider"));
                }
            }
            SetVelocity(id, velocity) => {
                self.require_dynamic(*id)?;
                self.require_unparked(*id)?;
                config.validate_velocity(velocity.linear, velocity.angular)?;
            }
            ApplyImpulse {
                body,
                linear,
                angular,
            } => {
                let kind = self
                    .body(*body)
                    .ok_or(PhysicsError::MissingBody(*body))?
                    .kind;
                self.require_unparked(*body)?;
                config.validate_impulse(kind, *linear, *angular)?;
            }

            SetKinematicTarget(id, target) => {
                let body = self.body(*id).ok_or(PhysicsError::MissingBody(*id))?;
                invalid_if(
                    body.kind != BodyKind::Kinematic,
                    "target on non-kinematic body",
                )?;
                self.require_unparked(*id)?;
                *target = config.validate_pose(*target)?;
                let start = config.relative_raw(body.pose.position)?;
                let end = config.relative_raw(target.position)?;
                let square = |v: i64| i128::from(v) * i128::from(v);
                require(
                    square(end[0] - start[0]) + square(end[1] - start[1])
                        <= square(i64::from(config.limits.max_motion.raw())),
                    "kinematic target motion",
                )?;
                for def in self.colliders.values().filter(|def| def.body == *id) {
                    config.check_segment_points(def, *target)?;
                }
            }
            MoveCharacter(_) => unreachable!("character commands are staged separately"),
            Park(id) => {
                let kind = self.body(*id).ok_or(PhysicsError::MissingBody(*id))?.kind;
                invalid_if(
                    kind == BodyKind::Static || is_keyed(id.0),
                    "park a static or keyed body",
                )?;
                self.require_unparked(*id)?;
                self.parked.insert(*id);
            }
            Unpark(id) => {
                self.body(*id).ok_or(PhysicsError::MissingBody(*id))?;
                invalid_if(!self.parked.remove(id), "unpark a body that is not parked")?;
            }
        }
        Ok(())
    }

    fn require_unparked(&self, id: BodyId) -> Result<(), PhysicsError> {
        invalid_if(self.parked.contains(&id), "command on a parked body")
    }

    fn require_unparked_collider(&self, id: ColliderId) -> Result<(), PhysicsError> {
        match self.collider(id) {
            Some(def) => self.require_unparked(def.body),
            None => Ok(()),
        }
    }

    /// Every joint on a body this batch parked or unparked must connect to a static body or to a
    /// body in the same parked state at the end of the batch.
    pub(crate) fn check_park_joints(&self, before: &BTreeSet<BodyId>) -> Result<(), PhysicsError> {
        let changed: BTreeSet<BodyId> =
            before.symmetric_difference(&self.parked).copied().collect();
        let open = |body: &BodyId, other: &BodyId| {
            changed.contains(body)
                && self
                    .bodies
                    .get(other)
                    .is_some_and(|def| def.kind != BodyKind::Static)
                && self.parked.contains(body) != self.parked.contains(other)
        };
        let unjoined = self.joints.values().any(|joint| {
            let [a, b] = joint.bodies;
            open(&a, &b) || open(&b, &a)
        });
        invalid_if(unjoined, "park or unpark splits a joint")
    }

    fn require_dynamic(&self, id: BodyId) -> Result<(), PhysicsError> {
        let kind = self.body(id).ok_or(PhysicsError::MissingBody(id))?.kind;
        invalid_if(
            !matches!(kind, BodyKind::Dynamic { .. }),
            "motion command on non-dynamic body",
        )
    }

    fn validate_character(
        &self,
        config: &PhysicsConfig,
        request: &CharacterMove,
    ) -> Result<BodyId, PhysicsError> {
        let mover = self
            .collider(request.collider)
            .ok_or(PhysicsError::MissingCollider(request.collider))?;
        let owner = mover.body;
        self.require_unparked(owner)?;
        let solid_count = self
            .colliders
            .values()
            .filter(|def| def.body == owner && def.kind != ColliderKind::Sensor)
            .count();
        invalid_if(
            mover.kind != ColliderKind::Solid
                || !matches!(mover.shape, ColliderShape::Convex(_))
                || self.bodies[&owner].kind != BodyKind::Kinematic
                || solid_count != 1,
            "character needs one solid convex mover on a kinematic body",
        )?;
        if let Some(id) = request.drop_through {
            let collider = self.collider(id).ok_or(PhysicsError::MissingCollider(id))?;
            invalid_if(
                !matches!(collider.kind, ColliderKind::OneWay { .. }),
                "drop-through target is not one-way",
            )?;
        }
        require(
            within_length(request.delta, i64::from(config.limits.max_motion.raw())),
            "character motion",
        )?;
        let max = config.limits.max_motion;
        invalid_if(
            !(Fx::ZERO..=Fx::ONE).contains(&request.min_ground_dot)
                || !(Fx(1)..=max).contains(&request.skin)
                || [
                    request.max_step_height,
                    request.min_step_depth,
                    request.snap_down,
                ]
                .into_iter()
                .any(|v| !(Fx::ZERO..=max).contains(&v)),
            "character settings",
        )?;
        Ok(owner)
    }
}

/// Unkeyed IDs must pass the high-water mark and raise it; keyed IDs skip it and must not be live.
fn reserve(
    high: &mut u64,
    new: u64,
    live: bool,
    len: usize,
    limit: u32,
) -> Result<(), PhysicsError> {
    if is_keyed(new) {
        invalid_if(live, "live keyed ID")?;
        return require(len < limit as usize, "object count");
    }
    invalid_if(new <= *high, "stale or zero ID")?;
    require(len < limit as usize, "object count")?;
    *high = new;
    Ok(())
}

pub(crate) fn invalid_if(condition: bool, rule: &'static str) -> Result<(), PhysicsError> {
    if condition {
        Err(PhysicsError::InvalidCommand(rule))
    } else {
        Ok(())
    }
}

pub(crate) fn contains_tile(bounds: TileRect, tile: TileCoord) -> bool {
    let dx = i64::from(tile.x) - i64::from(bounds.min.x);
    let dy = i64::from(tile.y) - i64::from(bounds.min.y);
    (0..i64::from(bounds.size[0])).contains(&dx) && (0..i64::from(bounds.size[1])).contains(&dy)
}

fn edit_tiles(
    config: &PhysicsConfig,
    bounds: TileRect,
    solid: &mut Vec<TileCoord>,
    edits: &[TileEdit],
) -> Result<(), PhysicsError> {
    require(
        edits.len() <= config.limits.max_tile_cells as usize,
        "tile edits",
    )?;
    invalid_if(
        edits.windows(2).any(|pair| pair[0].at >= pair[1].at),
        "tile edit order",
    )?;
    for edit in edits {
        invalid_if(!contains_tile(bounds, edit.at), "tile edit outside bounds")?;
        match (solid.binary_search(&edit.at), edit.solid) {
            (Ok(index), false) => {
                solid.remove(index);
            }
            (Err(index), true) => solid.insert(index, edit.at),
            _ => (),
        }
    }
    require(
        solid.len() <= config.limits.max_tile_cells as usize,
        "solid tile count",
    )
}

#[test]
fn indexed_removal_respects_current_owners() {
    use PhysicsCommand::*;
    let config = PhysicsConfig::default();
    let body = BodyDef {
        kind: BodyKind::Static,
        pose: Pose::default(),
        velocity: Velocity::default(),
    };
    let shape = |id| ColliderDef {
        body: BodyId(id),
        local_pose: LocalPose::default(),
        shape: ColliderShape::Convex(ConvexShape::Circle { radius: Fx::ONE }),
        kind: ColliderKind::Solid,
        filter: CollisionFilter::ALL,
        material: Material::default(),
    };
    let reused = ColliderId(keyed::KEYED + 7);
    let initial = CommandState::default()
        .stage(
            &config,
            &[
                InsertBody(BodyId(1), body),
                InsertBody(BodyId(2), body),
                InsertBody(BodyId(3), body),
                InsertCollider(reused, shape(1)),
            ],
        )
        .unwrap()
        .state;
    let batch = [
        RemoveCollider(reused),
        InsertCollider(reused, shape(2)),
        RemoveBody(BodyId(1)),
        InsertCollider(ColliderId(1), shape(3)),
        RemoveBody(BodyId(3)),
    ];
    let indexed = initial.stage(&config, &batch).unwrap().state;
    let mut scanned = initial;
    for command in &batch {
        scanned = scanned
            .stage(&config, std::slice::from_ref(command))
            .unwrap()
            .state;
    }
    scanned.tick = indexed.tick;
    assert_eq!(indexed, scanned);
    assert_eq!(indexed.collider(reused).unwrap().body, BodyId(2));
    assert!(indexed.collider(ColliderId(1)).is_none());
}
