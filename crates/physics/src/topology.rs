//! Canonical, versioned codec for the backend-independent command topology.
//!
//! `CommandState` keeps its maps ordered by ID, so encoding walks bodies,
//! colliders and joints in ascending ID order. Two states with the same tick,
//! high-water marks and topology therefore produce the same bytes regardless
//! of the order in which the commands that built them arrived. The format is
//! fixed-width little endian, like the checkpoint envelope, and its hash uses
//! the same domain-tagged hasher.

use crate::*;

pub const COMMAND_STATE_VERSION: u32 = 1;
const MAGIC: [u8; 4] = *b"LNCS";

impl CommandState {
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
    bytes.extend(MAGIC);
    put_u32(&mut bytes, COMMAND_STATE_VERSION);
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
    Ok(bytes)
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
