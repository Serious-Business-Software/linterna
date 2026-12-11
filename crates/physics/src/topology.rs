//! Canonical, versioned codec for the backend-independent command topology.
//!
//! `CommandState` keeps its maps ordered by ID, so encoding walks bodies,
//! colliders and joints in ascending ID order. Two states with the same tick,
//! high-water marks and topology therefore produce the same bytes regardless
//! of the order in which the commands that built them arrived. The format is
//! fixed-width little endian, like the checkpoint envelope, and its hash uses
//! the same domain-tagged hasher.

use crate::commands::contains_tile;
use crate::keyed::is_keyed;
use crate::*;
use std::collections::{BTreeMap, BTreeSet};

pub const COMMAND_STATE_VERSION: u32 = 1;
const MAGIC: [u8; 4] = *b"LNCS";
/// States that use edges or chains encode under their own magic and version, so legacy states
/// keep their bytes and an older build reads an extended state as `InvalidCheckpoint`.
pub const EXTENDED_COMMAND_STATE_VERSION: u32 = 1;
const EXTENDED_MAGIC: [u8; 4] = *b"LNCX";

impl CommandState {
    /// True when the state needs the extended encoding (`LNCX`): it holds an edge, a chain, a
    /// keyed ID or a parked body.
    pub fn is_extended(&self) -> bool {
        !self.parked.is_empty()
            || self.bodies.keys().any(|id| is_keyed(id.0))
            || self
                .colliders
                .iter()
                .any(|(id, def)| is_keyed(id.0) || def.shape.segment_parts().is_some())
    }

    /// Canonical bytes for this committed topology. Equal states encode identically.
    pub fn encode(&self) -> Result<Vec<u8>, PhysicsError> {
        encode_command_state(self)
    }
}

/// Encode the tick, ID high-water marks and ordered topology.
///
/// Layout: magic, version, tick, the three high-water marks, then the body,
/// collider and joint maps. Each map is a count followed by ascending IDs.
pub fn encode_command_state(state: &CommandState) -> Result<Vec<u8>, PhysicsError> {
    let mut bytes = Vec::new();
    if state.is_extended() {
        bytes.extend(EXTENDED_MAGIC);
        put_u32(&mut bytes, EXTENDED_COMMAND_STATE_VERSION);
    } else {
        bytes.extend(MAGIC);
        put_u32(&mut bytes, COMMAND_STATE_VERSION);
    }
    put_u64(&mut bytes, state.tick);
    for high in state.high_water {
        put_u64(&mut bytes, high);
    }
    put_u32(
        &mut bytes,
        count(state.bodies.len(), "command state bodies")?,
    );
    for (&id, def) in &state.bodies {
        put_u64(&mut bytes, id.0);
        put_body(&mut bytes, def)?;
    }
    put_u32(
        &mut bytes,
        count(state.colliders.len(), "command state colliders")?,
    );
    for (&id, def) in &state.colliders {
        put_u64(&mut bytes, id.0);
        put_collider(&mut bytes, def)?;
    }
    put_u32(
        &mut bytes,
        count(state.joints.len(), "command state joints")?,
    );
    for (&id, def) in &state.joints {
        put_u64(&mut bytes, id.0);
        put_joint(&mut bytes, def);
    }
    if state.is_extended() {
        put_u32(&mut bytes, count(state.parked.len(), "parked bodies")?);
        state.parked.iter().for_each(|id| put_u64(&mut bytes, id.0));
    }
    Ok(bytes)
}

/// The exact length of `encode_command_state(state)`, counted without encoding, so the fixed
/// backend can check its checkpoint budget every step cheaply. Mirrors the writers below.
pub(crate) fn encoded_len(state: &CommandState) -> usize {
    let pose = 20;
    let body = |def: &BodyDef| match def.kind {
        BodyKind::Dynamic { .. } => 11,
        _ => 1,
    } + pose + 12;
    let convex = |shape: &ConvexShape| match shape {
        ConvexShape::Circle { .. } => 5,
        ConvexShape::Polygon { vertices } => 5 + 8 * vertices.len(),
        _ => 9,
    };
    let shape = |shape: &ColliderShape| match shape {
        ColliderShape::Convex(inner) => 1 + convex(inner),
        ColliderShape::TileMap { solid, .. } => 21 + 8 * solid.len(),
        _ => shape.segment_parts().map_or(0, |(points, _, ghost, _, _)| {
            let ghosts: usize = ghost.iter().map(|g| 1 + 8 * usize::from(g.is_some())).sum();
            11 + 8 * points.len() + ghosts
        }),
    };
    let collider = |def: &ColliderDef| {
        let kind = match def.kind {
            ColliderKind::OneWay { .. } => 9,
            _ => 1,
        };
        20 + shape(&def.shape) + 16 + kind
    };
    let joint = |def: &JointDef| {
        33 + match def.kind {
            JointKind::Distance { .. } | JointKind::Weld { .. } => 5,
            JointKind::Revolute => 1,
            JointKind::Prismatic { travel, .. } => 14 + 8 * usize::from(travel.is_some()),
        }
    };
    let parked = match state.is_extended() {
        true => 4 + 8 * state.parked.len(),
        false => 0,
    };
    40 + 12
        + state
            .bodies
            .values()
            .map(|def| 8 + body(def))
            .sum::<usize>()
        + state
            .colliders
            .values()
            .map(|def| 8 + collider(def))
            .sum::<usize>()
        + state
            .joints
            .values()
            .map(|def| 8 + joint(def))
            .sum::<usize>()
        + parked
}

/// The topology hash is the checkpoint hash of its canonical bytes.
pub fn hash_command_state(bytes: &[u8]) -> StateHash {
    hash_checkpoint(bytes)
}

fn count(value: usize, name: &'static str) -> Result<u32, PhysicsError> {
    u32::try_from(value).map_err(|_| PhysicsError::LimitExceeded(name))
}

fn put_u32(bytes: &mut Vec<u8>, value: u32) {
    bytes.extend(value.to_le_bytes());
}

fn put_u64(bytes: &mut Vec<u8>, value: u64) {
    bytes.extend(value.to_le_bytes());
}

fn put_fx(bytes: &mut Vec<u8>, value: Fx) {
    put_u32(bytes, value.raw() as u32);
}

fn put_vec(bytes: &mut Vec<u8>, value: Vec2Fx) {
    put_fx(bytes, value.x);
    put_fx(bytes, value.y);
}

/// Positions are rebased first so equal world points have one encoding.
fn put_pos(bytes: &mut Vec<u8>, position: WorldPos) -> Result<(), PhysicsError> {
    let position = checked_rebase(position)?;
    for chunk in position.chunk {
        put_u32(bytes, chunk as u32);
    }
    for local in position.local {
        put_fx(bytes, local);
    }
    Ok(())
}

fn put_pose(bytes: &mut Vec<u8>, pose: Pose) -> Result<(), PhysicsError> {
    put_pos(bytes, pose.position)?;
    put_u32(bytes, pose.rotation.0);
    Ok(())
}

fn put_body(bytes: &mut Vec<u8>, def: &BodyDef) -> Result<(), PhysicsError> {
    match def.kind {
        BodyKind::Dynamic {
            mass,
            inertia,
            ccd,
            can_sleep,
        } => {
            bytes.push(0);
            put_fx(bytes, mass);
            put_fx(bytes, inertia);
            bytes.push(ccd as u8);
            bytes.push(can_sleep as u8);
        }
        BodyKind::Kinematic => bytes.push(1),
        BodyKind::Static => bytes.push(2),
    }
    put_pose(bytes, def.pose)?;
    put_vec(bytes, def.velocity.linear);
    put_fx(bytes, def.velocity.angular);
    Ok(())
}

fn put_collider(bytes: &mut Vec<u8>, def: &ColliderDef) -> Result<(), PhysicsError> {
    put_u64(bytes, def.body.0);
    put_vec(bytes, def.local_pose.offset);
    put_u32(bytes, def.local_pose.rotation.0);
    put_shape(bytes, &def.shape)?;
    put_u32(bytes, def.filter.layers);
    put_u32(bytes, def.filter.mask);
    put_fx(bytes, def.material.friction);
    put_fx(bytes, def.material.restitution);
    match def.kind {
        ColliderKind::Solid => bytes.push(0),
        ColliderKind::Sensor => bytes.push(1),
        ColliderKind::OneWay { local_normal } => {
            bytes.push(2);
            put_vec(bytes, local_normal);
        }
    }
    Ok(())
}

fn put_shape(bytes: &mut Vec<u8>, shape: &ColliderShape) -> Result<(), PhysicsError> {
    match shape {
        ColliderShape::Convex(convex) => {
            bytes.push(0);
            put_convex(bytes, convex)?;
        }
        ColliderShape::TileMap { bounds, solid } => {
            bytes.push(1);
            put_u32(bytes, bounds.min.x as u32);
            put_u32(bytes, bounds.min.y as u32);
            put_u32(bytes, bounds.size[0]);
            put_u32(bytes, bounds.size[1]);
            put_u32(bytes, count(solid.len(), "command state tiles")?);
            for tile in solid {
                put_u32(bytes, tile.x as u32);
                put_u32(bytes, tile.y as u32);
            }
        }
        ColliderShape::Edge(_) | ColliderShape::Chain(_) => {
            // Both share one layout; an edge is a two-point open chain starting at segment 0.
            let (points, closed, ghost, sided, first) = shape
                .segment_parts()
                .expect("edges and chains have segments");
            bytes.push(if closed || matches!(shape, ColliderShape::Chain(_)) {
                3
            } else {
                2
            });
            put_u32(bytes, count(points.len(), "command state chain points")?);
            points.iter().for_each(|&point| put_vec(bytes, point));
            bytes.push(closed as u8);
            for ghost in ghost {
                bytes.push(ghost.is_some() as u8);
                ghost.into_iter().for_each(|point| put_vec(bytes, point));
            }
            bytes.push((sided == Sidedness::One) as u8);
            put_u32(bytes, first);
        }
    }
    Ok(())
}

fn put_convex(bytes: &mut Vec<u8>, shape: &ConvexShape) -> Result<(), PhysicsError> {
    match shape {
        ConvexShape::Circle { radius } => {
            bytes.push(0);
            put_fx(bytes, *radius);
        }
        ConvexShape::Aabb { half_extents } => {
            bytes.push(1);
            put_vec(bytes, *half_extents);
        }
        ConvexShape::Box { half_extents } => {
            bytes.push(2);
            put_vec(bytes, *half_extents);
        }
        ConvexShape::Polygon { vertices } => {
            bytes.push(3);
            put_u32(
                bytes,
                count(vertices.len(), "command state polygon vertices")?,
            );
            for vertex in vertices {
                put_vec(bytes, *vertex);
            }
        }
        ConvexShape::Capsule {
            half_segment,
            radius,
        } => {
            bytes.push(4);
            put_fx(bytes, *half_segment);
            put_fx(bytes, *radius);
        }
    }
    Ok(())
}

fn put_joint(bytes: &mut Vec<u8>, def: &JointDef) {
    for body in def.bodies {
        put_u64(bytes, body.0);
    }
    for anchor in def.anchors {
        put_vec(bytes, anchor);
    }
    bytes.push(def.collide_connected as u8);
    match def.kind {
        JointKind::Distance { length } => {
            bytes.push(0);
            put_fx(bytes, length);
        }
        JointKind::Revolute => bytes.push(1),
        JointKind::Prismatic {
            local_axis_a,
            reference_angle,
            travel,
        } => {
            bytes.push(2);
            put_vec(bytes, local_axis_a);
            put_u32(bytes, reference_angle.0);
            match travel {
                Some([min, max]) => {
                    bytes.push(1);
                    put_fx(bytes, min);
                    put_fx(bytes, max);
                }
                None => bytes.push(0),
            }
        }
        JointKind::Weld { reference_angle } => {
            bytes.push(3);
            put_u32(bytes, reference_angle.0);
        }
    }
}

impl CommandState {
    /// Decode canonical bytes produced by [`CommandState::encode`].
    ///
    /// Structural invariants are checked here: one format version, ascending
    /// positive IDs inside their high-water mark, attached colliders and joints
    /// that name existing bodies, sorted tiles inside their bounds, and no
    /// trailing bytes. Semantic validation against a profile stays with the
    /// caller, as it does for the checkpoint envelope.
    pub fn decode(bytes: &[u8]) -> Result<Self, PhysicsError> {
        decode_command_state(bytes)
    }
}

pub fn decode_command_state(bytes: &[u8]) -> Result<CommandState, PhysicsError> {
    let mut reader = Reader::new(bytes);
    let magic = reader.take(MAGIC.len())?;
    let extended = magic == EXTENDED_MAGIC;
    if magic != MAGIC && !extended {
        return Err(PhysicsError::InvalidCheckpoint);
    }
    let version = if extended {
        EXTENDED_COMMAND_STATE_VERSION
    } else {
        COMMAND_STATE_VERSION
    };
    if reader.word()? != version {
        return Err(PhysicsError::IncompatibleCheckpoint);
    }
    let tick = reader.long()?;
    let mut high_water = [0u64; 3];
    for high in &mut high_water {
        *high = reader.long()?;
    }
    let mut bodies = BTreeMap::new();
    let body_count = reader.count(BODY_MIN_BYTES)?;
    let mut previous = 0;
    for _ in 0..body_count {
        let id = next_id(&mut reader, &mut previous, high_water[0], extended)?;
        bodies.insert(BodyId(id), read_body(&mut reader)?);
    }
    let mut colliders = BTreeMap::new();
    let collider_count = reader.count(COLLIDER_MIN_BYTES)?;
    previous = 0;
    for _ in 0..collider_count {
        let id = next_id(&mut reader, &mut previous, high_water[1], extended)?;
        let def = read_collider(&mut reader, extended)?;
        if !bodies.contains_key(&def.body) {
            return Err(PhysicsError::InvalidCheckpoint);
        }
        colliders.insert(ColliderId(id), def);
    }
    let mut joints = BTreeMap::new();
    let joint_count = reader.count(JOINT_MIN_BYTES)?;
    previous = 0;
    for _ in 0..joint_count {
        let id = next_id(&mut reader, &mut previous, high_water[2], false)?;
        let def = read_joint(&mut reader)?;
        if def.bodies[0] == def.bodies[1]
            || def.bodies.iter().any(|body| is_keyed(body.0))
            || def.bodies.iter().any(|body| !bodies.contains_key(body))
        {
            return Err(PhysicsError::InvalidCheckpoint);
        }
        joints.insert(JointId(id), def);
    }
    let mut parked = BTreeSet::new();
    if extended {
        let parked_count = reader.count(8)?;
        previous = 0;
        for _ in 0..parked_count {
            let id = reader.long()?;
            let parkable = bodies
                .get(&BodyId(id))
                .is_some_and(|def| def.kind != BodyKind::Static);
            if id <= previous || is_keyed(id) || !parkable {
                return Err(PhysicsError::InvalidCheckpoint);
            }
            previous = id;
            parked.insert(BodyId(id));
        }
    }
    if !reader.is_empty() {
        return Err(PhysicsError::InvalidCheckpoint);
    }
    let state = CommandState {
        tick,
        high_water,
        bodies,
        colliders,
        joints,
        parked,
    };
    if state.check_park_joints(&BTreeSet::new()).is_err() {
        return Err(PhysicsError::InvalidCheckpoint);
    }
    // One encoding per state: an extended magic on a legacy state is not canonical.
    if state.is_extended() != extended {
        return Err(PhysicsError::InvalidCheckpoint);
    }
    Ok(state)
}

/// Bodies, colliders and joints occupy at least this many bytes, so a count
/// larger than the remaining input divided by this bound is corrupt.
const BODY_MIN_BYTES: usize = 41;
const COLLIDER_MIN_BYTES: usize = 46;
const JOINT_MIN_BYTES: usize = 42;

fn next_id(
    reader: &mut Reader<'_>,
    previous: &mut u64,
    high_water: u64,
    keyed: bool,
) -> Result<u64, PhysicsError> {
    let id = reader.long()?;
    if id == 0 || id <= *previous || (id > high_water && !(keyed && is_keyed(id))) {
        return Err(PhysicsError::InvalidCheckpoint);
    }
    *previous = id;
    Ok(id)
}

struct Reader<'a> {
    input: &'a [u8],
}

impl<'a> Reader<'a> {
    fn new(input: &'a [u8]) -> Self {
        Self { input }
    }

    fn take(&mut self, len: usize) -> Result<&'a [u8], PhysicsError> {
        let (head, tail) = self
            .input
            .split_at_checked(len)
            .ok_or(PhysicsError::InvalidCheckpoint)?;
        self.input = tail;
        Ok(head)
    }

    fn byte(&mut self) -> Result<u8, PhysicsError> {
        Ok(self.take(1)?[0])
    }

    fn word(&mut self) -> Result<u32, PhysicsError> {
        Ok(u32::from_le_bytes(
            self.take(4)?.try_into().expect("word is four bytes"),
        ))
    }

    fn long(&mut self) -> Result<u64, PhysicsError> {
        Ok(u64::from_le_bytes(
            self.take(8)?.try_into().expect("long is eight bytes"),
        ))
    }

    fn signed(&mut self) -> Result<i32, PhysicsError> {
        Ok(i32::from_le_bytes(
            self.take(4)?.try_into().expect("signed is four bytes"),
        ))
    }

    fn fx(&mut self) -> Result<Fx, PhysicsError> {
        Ok(Fx(self.signed()?))
    }

    fn vector(&mut self) -> Result<Vec2Fx, PhysicsError> {
        Ok(Vec2Fx::new(self.fx()?, self.fx()?))
    }

    fn flag(&mut self) -> Result<bool, PhysicsError> {
        match self.byte()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(PhysicsError::InvalidCheckpoint),
        }
    }

    fn count(&mut self, min_bytes: usize) -> Result<usize, PhysicsError> {
        let count = self.word()? as usize;
        if count > self.input.len() / min_bytes {
            return Err(PhysicsError::InvalidCheckpoint);
        }
        Ok(count)
    }

    fn is_empty(&self) -> bool {
        self.input.is_empty()
    }
}

fn read_pos(reader: &mut Reader<'_>) -> Result<WorldPos, PhysicsError> {
    let position = WorldPos {
        chunk: [reader.signed()?, reader.signed()?],
        local: [reader.fx()?, reader.fx()?],
    };
    let canonical = checked_rebase(position).map_err(|_| PhysicsError::InvalidCheckpoint)?;
    if canonical != position {
        return Err(PhysicsError::InvalidCheckpoint);
    }
    Ok(position)
}

fn read_pose(reader: &mut Reader<'_>) -> Result<Pose, PhysicsError> {
    Ok(Pose {
        position: read_pos(reader)?,
        rotation: Angle(reader.word()?),
    })
}

fn read_body(reader: &mut Reader<'_>) -> Result<BodyDef, PhysicsError> {
    let kind = match reader.byte()? {
        0 => BodyKind::Dynamic {
            mass: reader.fx()?,
            inertia: reader.fx()?,
            ccd: reader.flag()?,
            can_sleep: reader.flag()?,
        },
        1 => BodyKind::Kinematic,
        2 => BodyKind::Static,
        _ => return Err(PhysicsError::InvalidCheckpoint),
    };
    Ok(BodyDef {
        kind,
        pose: read_pose(reader)?,
        velocity: Velocity {
            linear: reader.vector()?,
            angular: reader.fx()?,
        },
    })
}

fn read_collider(reader: &mut Reader<'_>, extended: bool) -> Result<ColliderDef, PhysicsError> {
    let body = BodyId(reader.long()?);
    let local_pose = LocalPose {
        offset: reader.vector()?,
        rotation: Angle(reader.word()?),
    };
    let shape = read_shape(reader, extended)?;
    let filter = CollisionFilter {
        layers: reader.word()?,
        mask: reader.word()?,
    };
    let material = Material {
        friction: reader.fx()?,
        restitution: reader.fx()?,
    };
    let kind = match reader.byte()? {
        0 => ColliderKind::Solid,
        1 => ColliderKind::Sensor,
        2 => ColliderKind::OneWay {
            local_normal: reader.vector()?,
        },
        _ => return Err(PhysicsError::InvalidCheckpoint),
    };
    Ok(ColliderDef {
        body,
        local_pose,
        shape,
        filter,
        material,
        kind,
    })
}

fn read_shape(reader: &mut Reader<'_>, extended: bool) -> Result<ColliderShape, PhysicsError> {
    match reader.byte()? {
        0 => Ok(ColliderShape::Convex(read_convex(reader)?)),
        1 => {
            let bounds = TileRect {
                min: TileCoord {
                    x: reader.signed()?,
                    y: reader.signed()?,
                },
                size: [reader.word()?, reader.word()?],
            };
            let count = reader.count(TILE_MIN_BYTES)?;
            let mut solid: Vec<TileCoord> = Vec::with_capacity(count);
            for _ in 0..count {
                let tile = TileCoord {
                    x: reader.signed()?,
                    y: reader.signed()?,
                };
                if !contains_tile(bounds, tile) || solid.last().is_some_and(|last| *last >= tile) {
                    return Err(PhysicsError::InvalidCheckpoint);
                }
                solid.push(tile);
            }
            Ok(ColliderShape::TileMap { bounds, solid })
        }
        tag @ (2 | 3) if extended => {
            let count = reader.count(VERTEX_MIN_BYTES)?;
            if !(2..=MAX_CHAIN_POINTS).contains(&count) || (tag == 2 && count != 2) {
                return Err(PhysicsError::InvalidCheckpoint);
            }
            let points = (0..count)
                .map(|_| reader.vector())
                .collect::<Result<Vec<_>, _>>()?;
            let closed = reader.flag()?;
            let mut ghost = [None, None];
            for slot in &mut ghost {
                if reader.flag()? {
                    *slot = Some(reader.vector()?);
                }
            }
            let sided = match reader.flag()? {
                true => Sidedness::One,
                false => Sidedness::Two,
            };
            let first_segment = reader.word()?;
            if tag == 3 {
                let points = points.into();
                let chain = ChainShape {
                    points,
                    closed,
                    ghost,
                    sided,
                    first_segment,
                };
                return Ok(ColliderShape::Chain(chain));
            }
            if closed || first_segment != 0 {
                return Err(PhysicsError::InvalidCheckpoint);
            }
            let (a, b) = (points[0], points[1]);
            Ok(ColliderShape::Edge(EdgeShape { a, b, ghost, sided }))
        }
        _ => Err(PhysicsError::InvalidCheckpoint),
    }
}

const TILE_MIN_BYTES: usize = 8;
const VERTEX_MIN_BYTES: usize = 8;

fn read_convex(reader: &mut Reader<'_>) -> Result<ConvexShape, PhysicsError> {
    match reader.byte()? {
        0 => Ok(ConvexShape::Circle {
            radius: reader.fx()?,
        }),
        1 => Ok(ConvexShape::Aabb {
            half_extents: reader.vector()?,
        }),
        2 => Ok(ConvexShape::Box {
            half_extents: reader.vector()?,
        }),
        3 => {
            let count = reader.count(VERTEX_MIN_BYTES)?;
            if !(3..=64).contains(&count) {
                return Err(PhysicsError::InvalidCheckpoint);
            }
            let mut vertices = Vec::with_capacity(count);
            for _ in 0..count {
                vertices.push(reader.vector()?);
            }
            Ok(ConvexShape::Polygon { vertices })
        }
        4 => Ok(ConvexShape::Capsule {
            half_segment: reader.fx()?,
            radius: reader.fx()?,
        }),
        _ => Err(PhysicsError::InvalidCheckpoint),
    }
}

fn read_joint(reader: &mut Reader<'_>) -> Result<JointDef, PhysicsError> {
    let bodies = [BodyId(reader.long()?), BodyId(reader.long()?)];
    let anchors = [reader.vector()?, reader.vector()?];
    let collide_connected = reader.flag()?;
    let kind = match reader.byte()? {
        0 => JointKind::Distance {
            length: reader.fx()?,
        },
        1 => JointKind::Revolute,
        2 => JointKind::Prismatic {
            local_axis_a: reader.vector()?,
            reference_angle: Angle(reader.word()?),
            travel: if reader.flag()? {
                Some([reader.fx()?, reader.fx()?])
            } else {
                None
            },
        },
        3 => JointKind::Weld {
            reference_angle: Angle(reader.word()?),
        },
        _ => return Err(PhysicsError::InvalidCheckpoint),
    };
    Ok(JointDef {
        bodies,
        anchors,
        collide_connected,
        kind,
    })
}
