//! Wire format shared by all physics backends. They own their canonical state payload.

use crate::{BackendId, PhysicsConfig, PhysicsError, StateHash};
use game::StateHasher;

const MAGIC: [u8; 4] = *b"LNPH";
pub const CHECKPOINT_VERSION: u32 = 1;
/// The envelope of a state that uses edges, chains, keyed IDs or parking, with its own version.
const EXTENDED_MAGIC: [u8; 4] = *b"LNPX";
pub const EXTENDED_CHECKPOINT_VERSION: u32 = 1;

/// The same envelope as [`encode_checkpoint`] under `LNPX` and its own version.
pub fn encode_extended_checkpoint(
    id: &BackendId,
    config: &PhysicsConfig,
    tick: u64,
    state: &[u8],
) -> Result<Vec<u8>, PhysicsError> {
    let mut bytes = encode_checkpoint(id, config, tick, state)?;
    bytes[..4].copy_from_slice(&EXTENDED_MAGIC);
    bytes[4..8].copy_from_slice(&EXTENDED_CHECKPOINT_VERSION.to_le_bytes());
    Ok(bytes)
}

/// True when `bytes` carry the extended (`LNPX`) envelope magic.
pub fn is_extended_checkpoint(bytes: &[u8]) -> bool {
    bytes.starts_with(&EXTENDED_MAGIC)
}

#[derive(Debug)]
pub struct Checkpoint<'a> {
    pub tick: u64,
    pub state: &'a [u8],
}

/// Encode fixed-width little-endian fields, with lengths for names, config, and state.
pub fn encode_checkpoint(
    id: &BackendId,
    config: &PhysicsConfig,
    tick: u64,
    state: &[u8],
) -> Result<Vec<u8>, PhysicsError> {
    id.validate()?;
    let config = config.validate()?;
    let length = state.len();
    if length > config.limits.max_checkpoint_bytes as usize {
        return Err(PhysicsError::LimitExceeded("checkpoint state bytes"));
    }
    let settings = config_bytes(&config);
    let mut bytes = Vec::with_capacity(36 + id.name.len() + settings.len() + length);
    bytes.extend(MAGIC);
    bytes.extend(CHECKPOINT_VERSION.to_le_bytes());
    bytes.extend((id.name.len() as u32).to_le_bytes());
    bytes.extend(id.name.as_bytes());
    bytes.extend(id.revision.to_le_bytes());
    bytes.extend(id.numeric_profile.to_le_bytes());
    bytes.extend((settings.len() as u32).to_le_bytes());
    bytes.extend(settings);
    bytes.extend(tick.to_le_bytes());
    bytes.extend((length as u32).to_le_bytes());
    bytes.extend(state);
    Ok(bytes)
}

/// Validate the envelope (`LNPH` or `LNPX`) against the expected backend and canonical config.
/// The caller validates the returned state before replacing a live world.
pub fn decode_checkpoint<'a>(
    id: &BackendId,
    config: &PhysicsConfig,
    mut bytes: &'a [u8],
) -> Result<Checkpoint<'a>, PhysicsError> {
    id.validate()?;
    let config = config.validate()?;
    let version = match take(&mut bytes, MAGIC.len())? {
        magic if magic == MAGIC => CHECKPOINT_VERSION,
        magic if magic == EXTENDED_MAGIC => EXTENDED_CHECKPOINT_VERSION,
        _ => return Err(PhysicsError::InvalidCheckpoint),
    };
    if word(&mut bytes)? != version {
        return Err(PhysicsError::IncompatibleCheckpoint);
    }
    let name_len = word(&mut bytes)? as usize;
    if !(1..=64).contains(&name_len) {
        return Err(PhysicsError::InvalidCheckpoint);
    }
    let name = take(&mut bytes, name_len)?;
    let revision = word(&mut bytes)?;
    let numeric_profile = word(&mut bytes)?;
    let expected_config = config_bytes(&config);
    let config_len = word(&mut bytes)? as usize;
    if config_len != expected_config.len() {
        return Err(PhysicsError::InvalidCheckpoint);
    }
    let config_bytes = take(&mut bytes, config_len)?;
    let tick = u64::from_le_bytes(take_array(&mut bytes)?);
    let state_len = word(&mut bytes)? as usize;
    if state_len != bytes.len() || state_len > config.limits.max_checkpoint_bytes as usize {
        return Err(PhysicsError::InvalidCheckpoint);
    }
    if name != id.name.as_bytes()
        || revision != id.revision
        || numeric_profile != id.numeric_profile
        || config_bytes != expected_config
    {
        return Err(PhysicsError::IncompatibleCheckpoint);
    }
    Ok(Checkpoint { tick, state: bytes })
}

/// Domain-tag the same bytes used for the checkpoint, including its explicit lengths.
pub fn hash_checkpoint(bytes: &[u8]) -> StateHash {
    let mut hasher = StateHasher::new();
    hasher.write_u32(u32::from_le_bytes(*b"PHYS"));
    let len = bytes.len() as u64;
    hasher.write_u32(len as u32);
    hasher.write_u32((len >> 32) as u32);
    let mut chunks = bytes.chunks_exact(4);
    for word in &mut chunks {
        hasher.write_u32(u32::from_le_bytes(word.try_into().expect("exact chunks")));
    }
    let remainder = chunks.remainder();
    if !remainder.is_empty() {
        let mut last = [0; 4];
        last[..remainder.len()].copy_from_slice(remainder);
        hasher.write_u32(u32::from_le_bytes(last));
    }
    hasher.finish()
}

fn take<'a>(input: &mut &'a [u8], len: usize) -> Result<&'a [u8], PhysicsError> {
    let (prefix, remaining) = input
        .split_at_checked(len)
        .ok_or(PhysicsError::InvalidCheckpoint)?;
    *input = remaining;
    Ok(prefix)
}

fn take_array<const N: usize>(input: &mut &[u8]) -> Result<[u8; N], PhysicsError> {
    take(input, N)?
        .try_into()
        .map_err(|_| PhysicsError::InvalidCheckpoint)
}

fn word(input: &mut &[u8]) -> Result<u32, PhysicsError> {
    Ok(u32::from_le_bytes(take_array(input)?))
}

fn config_bytes(config: &PhysicsConfig) -> [u8; 96] {
    let limits = &config.limits;
    let solver = &config.solver;
    let sleep = &config.sleep;
    let origin = config.origin;
    let fields = [
        config.tick_hz,
        origin.chunk[0] as u32,
        origin.chunk[1] as u32,
        origin.local[0].raw() as u32,
        origin.local[1].raw() as u32,
        config.gravity.x.raw() as u32,
        config.gravity.y.raw() as u32,
        limits.scene_extent.raw() as u32,
        limits.max_motion.raw() as u32,
        limits.max_query.raw() as u32,
        limits.max_shape_extent.raw() as u32,
        limits.max_bodies,
        limits.max_colliders,
        limits.max_joints,
        limits.max_polygon_vertices,
        limits.max_tile_cells,
        limits.max_commands,
        limits.max_checkpoint_bytes,
        solver.iterations,
        solver.ccd_budget,
        solver.contact_slop.raw() as u32,
        sleep.linear_threshold.raw() as u32,
        sleep.angular_threshold.raw() as u32,
        sleep.consecutive_ticks,
    ];
    let mut encoded = [0; 96];
    for (chunk, field) in encoded.chunks_exact_mut(4).zip(fields) {
        chunk.copy_from_slice(&field.to_le_bytes());
    }
    encoded
}
