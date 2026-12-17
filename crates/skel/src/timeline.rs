//! Rule 10 for bone channels: what a key's value does to a bone's setup transform, and an animation applied to the
//! setup pose with Replace at full weight.

use crate::anim::{Animation, BoneChannel, Timeline};
use crate::curve::sample;
use crate::data::{BoneData, Local};
use fixed::{Fx, Sat};

/// The field of `local` that `channel` keys.
pub fn channel_mut(local: &mut Local, channel: BoneChannel) -> &mut Fx {
    match channel {
        BoneChannel::Rotate => &mut local.rotation,
        BoneChannel::X => &mut local.x,
        BoneChannel::Y => &mut local.y,
        BoneChannel::ScaleX => &mut local.scale_x,
        BoneChannel::ScaleY => &mut local.scale_y,
        BoneChannel::ShearX => &mut local.shear_x,
        BoneChannel::ShearY => &mut local.shear_y,
    }
}

/// The value of `local`'s field that `channel` keys.
pub fn channel_of(local: &Local, channel: BoneChannel) -> Fx {
    *channel_mut(&mut local.clone(), channel)
}

/// Whether `channel` multiplies its setup value (scale) rather than adding to it.
pub fn multiplies(channel: BoneChannel) -> bool {
    matches!(channel, BoneChannel::ScaleX | BoneChannel::ScaleY)
}

/// The channel's value for a key value `v` (raw `Fx`): rotation, translation and shear add to `setup`; scale
/// multiplies it (`setup * v`). Saturates (rule 7).
pub fn keyed_value(setup: Fx, channel: BoneChannel, v: i64, sat: &mut Sat) -> Fx {
    let key = sat.narrow(v);
    if multiplies(channel) {
        setup.mul_sat_c(key, sat)
    } else {
        setup.add_sat_c(key, sat)
    }
}

impl Animation {
    /// Sets every bone channel this animation keys to its value at `time_us`, replacing the value in `locals`,
    /// which start as the setup pose (one per bone). Channels it does not key are left alone.
    pub fn apply_bones(
        &self,
        bones: &[BoneData],
        time_us: u32,
        locals: &mut [Local],
        sat: &mut Sat,
    ) {
        for timeline in &self.timelines {
            let Timeline::Bone {
                bone,
                channel,
                keys,
            } = timeline
            else {
                continue;
            };
            let (Some(data), Some(local), Some(v)) = (
                bones.get(usize::from(*bone)),
                locals.get_mut(usize::from(*bone)),
                sample(keys, time_us),
            ) else {
                continue;
            };
            let setup = channel_of(&data.setup, *channel);
            *channel_mut(local, *channel) = keyed_value(setup, *channel, v, sat);
        }
    }
}
