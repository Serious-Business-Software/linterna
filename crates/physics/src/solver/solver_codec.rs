//! `LNFX`: the `LNFS` layout plus segment contact features and a parked flag per body (structure only).

use super::{MAGIC_LEN, Reader, put_fx, put_pose, put_u32, put_u64, put_vec};
use crate::*;
use std::collections::BTreeMap;

const LNFX_MAGIC: [u8; 4] = *b"LNFX";
pub const LNFX_VERSION: u32 = 1;

/// One body row: pose, velocity, sleep history and whether it is parked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BodyRow {
    pub pose: Pose,
    pub velocity: Velocity,
    pub sleeping: bool,
    pub still: u32,
    pub parked: bool,
}

/// One joint's warm-start impulses.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct JointWarm {
    pub linear: [Fx; 2],
    pub angular: Fx,
    pub limit: Fx,
}

/// What a contact warm-start row is keyed by: a manifold slot, a tile, or a segment index.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Feature {
    Point(u32),
    Tile(TileCoord),
    Segment(u32),
}

/// Contact rows hold normal and tangent impulses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SolverPayload {
    pub position_iterations: u32,
    pub topology: CommandState,
    pub bodies: BTreeMap<BodyId, BodyRow>,
    pub joints: BTreeMap<JointId, JointWarm>,
    pub contacts: BTreeMap<(ColliderId, ColliderId, Feature), [Fx; 2]>,
}

fn put_len(bytes: &mut Vec<u8>, len: usize) -> Result<(), PhysicsError> {
    let len = u32::try_from(len).map_err(|_| PhysicsError::LimitExceeded("checkpoint count"))?;
    put_u32(bytes, len);
    Ok(())
}

pub fn encode_lnfx(payload: &SolverPayload) -> Result<Vec<u8>, PhysicsError> {
    let topology = payload.topology.encode()?;
    let mut bytes = Vec::from(LNFX_MAGIC);
    put_u32(&mut bytes, LNFX_VERSION);
    put_u32(&mut bytes, payload.position_iterations);
    put_len(&mut bytes, topology.len())?;
    bytes.extend(topology);
    put_len(&mut bytes, payload.bodies.len())?;
    for (&id, body) in &payload.bodies {
        put_u64(&mut bytes, id.0);
        put_pose(&mut bytes, body.pose)?;
        put_vec(&mut bytes, body.velocity.linear);
        put_fx(&mut bytes, body.velocity.angular);
        bytes.push(body.sleeping as u8);
        put_u32(&mut bytes, body.still);
        bytes.push(body.parked as u8);
    }
    put_len(&mut bytes, payload.joints.len())?;
    for (&id, warm) in &payload.joints {
        put_u64(&mut bytes, id.0);
        let values = [warm.linear[0], warm.linear[1], warm.angular, warm.limit];
        values.iter().for_each(|&value| put_fx(&mut bytes, value));
    }
    put_len(&mut bytes, payload.contacts.len())?;
    for (&(first, second, feature), impulse) in &payload.contacts {
        put_u64(&mut bytes, first.0);
        put_u64(&mut bytes, second.0);
        let (tag, words) = match feature {
            Feature::Point(slot) => (0, vec![slot]),
            Feature::Tile(tile) => (1, vec![tile.x as u32, tile.y as u32]),
            Feature::Segment(index) => (2, vec![index]),
        };
        bytes.push(tag);
        words.into_iter().for_each(|word| put_u32(&mut bytes, word));
        impulse.iter().for_each(|&value| put_fx(&mut bytes, value));
    }
    Ok(bytes)
}

/// A wrong magic is `InvalidCheckpoint`, a wrong version `IncompatibleCheckpoint`.
pub fn decode_lnfx(bytes: &[u8]) -> Result<SolverPayload, PhysicsError> {
    let corrupt = |bad: bool| (!bad).then_some(()).ok_or(PhysicsError::InvalidCheckpoint);
    let mut reader = Reader::new(bytes);
    corrupt(reader.take(MAGIC_LEN)? != LNFX_MAGIC)?;
    if reader.word()? != LNFX_VERSION {
        return Err(PhysicsError::IncompatibleCheckpoint);
    }
    let position_iterations = reader.word()?;
    let topology_len = reader.word()? as usize;
    let topology = CommandState::decode(reader.take(topology_len)?)
        .map_err(|_| PhysicsError::InvalidCheckpoint)?;
    let body_count = reader.word()? as usize;
    corrupt(body_count != topology.bodies.len())?;
    let mut bodies = BTreeMap::new();
    for _ in 0..body_count {
        let id = BodyId(reader.long()?);
        corrupt(!topology.bodies.contains_key(&id) || bodies.keys().last() >= Some(&id))?;
        let (pose, linear, angular) = (reader.pose()?, reader.vector()?, reader.fx()?);
        let (sleeping, still, parked) = (reader.flag()?, reader.word()?, reader.flag()?);
        let velocity = Velocity { linear, angular };
        let row = BodyRow {
            pose,
            velocity,
            sleeping,
            still,
            parked,
        };
        bodies.insert(id, row);
    }
    let joint_count = reader.word()? as usize;
    corrupt(joint_count > topology.joints.len())?;
    let mut joints = BTreeMap::new();
    for _ in 0..joint_count {
        let id = JointId(reader.long()?);
        corrupt(!topology.joints.contains_key(&id) || joints.keys().last() >= Some(&id))?;
        let (linear, angular, limit) = ([reader.fx()?, reader.fx()?], reader.fx()?, reader.fx()?);
        let warm = JointWarm {
            linear,
            angular,
            limit,
        };
        joints.insert(id, warm);
    }
    let contact_count = reader.word()? as usize;
    corrupt(contact_count > bytes.len() / 29)?;
    let mut contacts = BTreeMap::new();
    for _ in 0..contact_count {
        let (first, second) = (ColliderId(reader.long()?), ColliderId(reader.long()?));
        corrupt(!topology.colliders.contains_key(&first))?;
        corrupt(!topology.colliders.contains_key(&second))?;
        let feature = match reader.take(1)?[0] {
            0 => Feature::Point(reader.word()?),
            1 => Feature::Tile(TileCoord {
                x: reader.signed()?,
                y: reader.signed()?,
            }),
            2 => Feature::Segment(reader.word()?),
            _ => return Err(PhysicsError::InvalidCheckpoint),
        };
        let key = (first, second, feature);
        corrupt(contacts.keys().last() >= Some(&key))?;
        contacts.insert(key, [reader.fx()?, reader.fx()?]);
    }
    corrupt(!reader.is_empty())?;
    Ok(SolverPayload {
        position_iterations,
        topology,
        bodies,
        joints,
        contacts,
    })
}
