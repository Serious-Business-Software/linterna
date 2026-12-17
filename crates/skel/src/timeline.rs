//! Rule 10: what each timeline's keys do to the setup pose, and an animation applied with Replace at full weight.

use crate::anim::{Animation, BoneChannel, ColorChannel, DeformKey, Timeline};
use crate::curve::{Round, round_div, sample, sample_with, segment};
use crate::data::{BoneData, Local, SkeletonData};
use fixed::{Fx, Sat, Vec2Fx};
use game::Rgba;

/// A slot's current attachment name and colour.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlotPose {
    pub attachment: Option<String>,
    pub color: Rgba,
}

/// An IK constraint's current mix and bend direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IkPose {
    pub mix: Fx,
    pub bend_positive: bool,
}

/// A slot's keyed deform: the skin and attachment the timeline names, and one offset per vertex. It applies only
/// while the slot shows that attachment from that skin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Deform {
    pub skin: u16,
    pub attachment: String,
    pub offsets: Vec<Vec2Fx>,
}

/// Every animated value before world transforms are computed: the setup pose, then what animations write.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Channels {
    pub locals: Vec<Local>,
    pub slots: Vec<SlotPose>,
    pub draw_order: Vec<u16>,
    pub deforms: Vec<Option<Deform>>,
    pub ik: Vec<IkPose>,
}

impl SkeletonData {
    /// The setup pose's channels: setup locals, attachments and colours, the slots in order, no deforms, and each
    /// IK constraint's setup mix and bend.
    pub fn setup_channels(&self) -> Channels {
        Channels {
            locals: self.bones.iter().map(|b| b.setup).collect(),
            slots: self
                .slots
                .iter()
                .map(|s| SlotPose {
                    attachment: s.attachment.clone(),
                    color: s.color,
                })
                .collect(),
            draw_order: (0..self.slots.len() as u16).collect(),
            deforms: vec![None; self.slots.len()],
            ik: self
                .ik
                .iter()
                .map(|k| IkPose {
                    mix: k.mix,
                    bend_positive: k.bend_positive,
                })
                .collect(),
        }
    }
}

fn color_mut(c: &mut Rgba, channel: ColorChannel) -> &mut u8 {
    match channel {
        ColorChannel::R => &mut c.r,
        ColorChannel::G => &mut c.g,
        ColorChannel::B => &mut c.b,
        ColorChannel::A => &mut c.a,
    }
}

/// `setup * key / 255`, rounded to nearest, ties to even (rule 10); `key` is clamped to 0..=255.
pub fn color_value(setup: u8, key: i64) -> u8 {
    round_div(i128::from(setup) * i128::from(key.clamp(0, 255)), 255) as u8
}

/// A stepped channel's value at `t`: the last key at or before `t`, or the first key before it.
pub fn stepped<T>(keys: &[(u32, T)], t: u32) -> Option<&T> {
    let i = keys.partition_point(|k| k.0 <= t);
    keys.get(i.saturating_sub(1)).map(|k| &k.1)
}

/// The deform offsets at `t`: the first key's before it, the last key's after it, otherwise each vertex moved from
/// one key's offset toward the next by the curve's fraction (0 to 65536), flooring.
pub fn deform_at(keys: &[DeformKey], t: u32, sat: &mut Sat) -> Option<Vec<Vec2Fx>> {
    let i = keys.partition_point(|k| k.time_us <= t);
    let a = keys.get(i.saturating_sub(1))?;
    let Some(b) = keys.get(i).filter(|_| i > 0) else {
        return Some(a.offsets.clone());
    };
    let f = i128::from(segment(&a.curve, t, (a.time_us, 0), (b.time_us, 65536)));
    let mut mix = |p: Fx, q: Fx| {
        let d = i128::from(q.raw()) - i128::from(p.raw());
        sat.narrow_wide(i128::from(p.raw()) + (d * f).div_euclid(65536))
    };
    let pairs = a.offsets.iter().zip(&b.offsets);
    Some(
        pairs
            .map(|(p, q)| Vec2Fx::new(mix(p.x, q.x), mix(p.y, q.y)))
            .collect(),
    )
}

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
        self.apply_bone_keys(&|i| bones.get(i).map(|b| b.setup), time_us, locals, sat);
    }

    /// The raw keys for an Add entry (rule 14): per bone, each keyed channel's key value (a delta for rotation,
    /// translation and shear, a multiplier for scale) and the neutral `Local::default()` elsewhere.
    pub fn bone_keys(&self, bones: usize, time_us: u32, sat: &mut Sat) -> Vec<Local> {
        let mut out = vec![Local::default(); bones];
        let neutral = |i: usize| (i < bones).then(Local::default);
        self.apply_bone_keys(&neutral, time_us, &mut out, sat);
        out
    }

    fn apply_bone_keys(
        &self,
        setup: &dyn Fn(usize) -> Option<Local>,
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
                setup(usize::from(*bone)),
                locals.get_mut(usize::from(*bone)),
                sample(keys, time_us),
            ) else {
                continue;
            };
            let setup = channel_of(&data, *channel);
            *channel_mut(local, *channel) = keyed_value(setup, *channel, v, sat);
        }
    }
}

impl Animation {
    /// Sets every channel this animation keys to its value at `time_us`, replacing the value in `ch` at full weight:
    /// bones as [`Animation::apply_bones`], colours, attachments, deforms, the draw order and IK mix and bend
    /// (rule 10). Events are not channels.
    pub fn apply(&self, data: &SkeletonData, time_us: u32, ch: &mut Channels, sat: &mut Sat) {
        self.apply_for(data, time_us, ch, None, sat);
    }

    /// [`Animation::apply`] for a skeleton showing the skin set `skins`: a deform timeline then applies only while
    /// its slot shows its attachment from its skin (rule 18), so an animation that deforms several attachments of
    /// one slot keeps the one shown. Without `skins` every deform timeline applies in data order.
    pub fn apply_for(
        &self,
        data: &SkeletonData,
        time_us: u32,
        ch: &mut Channels,
        skins: Option<&[u16]>,
        sat: &mut Sat,
    ) {
        self.apply_bones(&data.bones, time_us, &mut ch.locals, sat);
        let t = time_us;
        for timeline in &self.timelines {
            match timeline {
                Timeline::Color {
                    slot,
                    channel,
                    keys,
                } => {
                    let i = usize::from(*slot);
                    let (Some(pose), Some(setup), Some(v)) = (
                        ch.slots.get_mut(i),
                        data.slots.get(i),
                        sample_with(keys, t, Round::Nearest),
                    ) else {
                        continue;
                    };
                    let setup = *color_mut(&mut setup.color.clone(), *channel);
                    *color_mut(&mut pose.color, *channel) = color_value(setup, v);
                }
                Timeline::Attachment { slot, keys } => {
                    if let (Some(pose), Some(name)) =
                        (ch.slots.get_mut(usize::from(*slot)), stepped(keys, t))
                    {
                        pose.attachment = name.clone();
                    }
                }
                Timeline::Deform { .. } => {}
                Timeline::DrawOrder { keys } => {
                    if let Some(order) = stepped(keys, t) {
                        let setup = || (0..data.slots.len() as u16).collect();
                        ch.draw_order = order.clone().unwrap_or_else(setup);
                    }
                }
                Timeline::IkMix { constraint, keys } => {
                    if let (Some(k), Some(v)) =
                        (ch.ik.get_mut(usize::from(*constraint)), sample(keys, t))
                    {
                        k.mix = sat.narrow(v);
                    }
                }
                Timeline::IkBend { constraint, keys } => {
                    if let (Some(k), Some(b)) =
                        (ch.ik.get_mut(usize::from(*constraint)), stepped(keys, t))
                    {
                        k.bend_positive = *b;
                    }
                }
                Timeline::Bone { .. } | Timeline::Event { .. } => {}
            }
        }
        for timeline in &self.timelines {
            let Timeline::Deform {
                slot,
                skin,
                attachment,
                keys,
            } = timeline
            else {
                continue;
            };
            let shown = |ch: &Channels| {
                let showing = ch
                    .slots
                    .get(usize::from(*slot))
                    .and_then(|p| p.attachment.as_deref());
                let from = |s: &[u16]| data.resolve(s, *slot, attachment).map(|r| r.0);
                showing == Some(attachment.as_str()) && skins.and_then(from) == Some(*skin)
            };
            if skins.is_some() && !shown(ch) {
                continue;
            }
            if let (Some(d), Some(offsets)) = (
                ch.deforms.get_mut(usize::from(*slot)),
                deform_at(keys, t, sat),
            ) {
                let (skin, attachment) = (*skin, attachment.clone());
                *d = Some(Deform {
                    skin,
                    attachment,
                    offsets,
                });
            }
        }
    }
}
