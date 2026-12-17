//! Rule 14's per-channel blend of one entry's values over the pose the lower tracks left. An animation's values
//! are computed in full (`Animation::apply` over a copy of `base`), then each channel moves from `base` toward them
//! by the entry's weight, so a channel the animation does not key is left as `base`.

use crate::anim::BoneChannel;
use crate::curve::round_div;
use crate::data::Local;
use crate::timeline::{Channels, Deform, IkPose, SlotPose, channel_mut, channel_of, multiplies};
use fixed::{Fx, Sat, Vec2Fx};
use game::Rgba;

const CHANNELS: [BoneChannel; 7] = [
    BoneChannel::Rotate,
    BoneChannel::X,
    BoneChannel::Y,
    BoneChannel::ScaleX,
    BoneChannel::ScaleY,
    BoneChannel::ShearX,
    BoneChannel::ShearY,
];

/// 360 degrees as a raw `Fx` of degrees.
const TURN: i128 = 360 << 16;

/// `base + (v - base) * w`, flooring and saturating.
pub fn mix_fx(base: Fx, v: Fx, w: Fx, sat: &mut Sat) -> Fx {
    let d = i128::from(v.raw()) - i128::from(base.raw());
    sat.narrow_wide(i128::from(base.raw()) + (d * i128::from(w.raw())).div_euclid(65536))
}

/// [`mix_fx`] for degrees along the shorter arc: a difference of exactly 180 degrees turns positively.
pub fn mix_rotation(base: Fx, v: Fx, w: Fx, sat: &mut Sat) -> Fx {
    let mut d = (i128::from(v.raw()) - i128::from(base.raw())).rem_euclid(TURN);
    if d > TURN / 2 {
        d -= TURN;
    }
    sat.narrow_wide(i128::from(base.raw()) + (d * i128::from(w.raw())).div_euclid(65536))
}

/// A colour channel from `base` toward `v`, rounded to nearest, ties to even.
pub fn mix_u8(base: u8, v: u8, w: Fx) -> u8 {
    let whole = i128::from(base) * 65536 + (i128::from(v) - i128::from(base)) * i128::from(w.raw());
    round_div(whole, 65536).clamp(0, 255) as u8
}

fn mix_local(base: &Local, v: &Local, w: Fx, sat: &mut Sat) -> Local {
    let mut out = *base;
    for channel in CHANNELS {
        let (b, t) = (channel_of(base, channel), channel_of(v, channel));
        *channel_mut(&mut out, channel) = match channel {
            BoneChannel::Rotate => mix_rotation(b, t, w, sat),
            _ => mix_fx(b, t, w, sat),
        };
    }
    out
}

fn mix_color(base: Rgba, v: Rgba, w: Fx) -> Rgba {
    let m = |b, t| mix_u8(b, t, w);
    Rgba::new(
        m(base.r, v.r),
        m(base.g, v.g),
        m(base.b, v.b),
        m(base.a, v.a),
    )
}

/// A deform from `base` toward `v` (rule 14): offsets move by `w`, a missing side counting as zero offsets of the
/// other's attachment; deforms of different attachments switch whole at a weight of one half, like attachments.
fn mix_deform(base: &Option<Deform>, v: &Option<Deform>, w: Fx, sat: &mut Sat) -> Option<Deform> {
    let (from, to) = match (base, v) {
        (None, None) => return None,
        (Some(b), Some(t)) if (&b.skin, &b.attachment) != (&t.skin, &t.attachment) => {
            return if w.raw() >= Fx::ONE.raw() / 2 {
                v
            } else {
                base
            }
            .clone();
        }
        (b, t) => (b.as_ref(), t.as_ref()),
    };
    let shape = to.or(from)?;
    let at = |d: Option<&Deform>, i: usize| {
        let p = d.and_then(|d| d.offsets.get(i)).copied();
        p.unwrap_or(Vec2Fx::ZERO)
    };
    let n = shape.offsets.len();
    let offsets = (0..n).map(|i| {
        let (p, q) = (at(from, i), at(to, i));
        Vec2Fx::new(mix_fx(p.x, q.x, w, sat), mix_fx(p.y, q.y, w, sat))
    });
    let offsets = offsets.collect();
    Some(Deform {
        offsets,
        ..shape.clone()
    })
}

/// Rule 14's Replace result of `target` over `base` at weight `w`: numeric channels move by `w` (rotation along
/// the shorter arc, colours rounded to nearest); attachments, the draw order and IK bend take `target`'s from a
/// weight of one half. At full weight the result is `target`.
pub fn replace(base: &Channels, target: &Channels, w: Fx, sat: &mut Sat) -> Channels {
    if w == Fx::ONE {
        return target.clone();
    }
    let half = w.raw() >= Fx::ONE.raw() / 2;
    let pairs = base.locals.iter().zip(&target.locals);
    let locals = pairs.map(|(b, t)| mix_local(b, t, w, sat)).collect();
    let slots = base.slots.iter().zip(&target.slots).map(|(b, t)| SlotPose {
        attachment: if half { &t.attachment } else { &b.attachment }.clone(),
        color: mix_color(b.color, t.color, w),
    });
    let slots = slots.collect();
    let pairs = base.deforms.iter().zip(&target.deforms);
    let deforms = pairs
        .map(|(b, t)| {
            if b == t {
                b.clone()
            } else {
                mix_deform(b, t, w, sat)
            }
        })
        .collect();
    let ik = base.ik.iter().zip(&target.ik).map(|(b, t)| IkPose {
        mix: mix_fx(b.mix, t.mix, w, sat),
        bend_positive: if half { t } else { b }.bend_positive,
    });
    Channels {
        locals,
        slots,
        draw_order: if half { target } else { base }.draw_order.clone(),
        deforms,
        ik: ik.collect(),
    }
}

/// Rule 14's Add result over `base` at weight `w`: rotation, translation and shear gain `key * w`; scale is
/// multiplied by `1 + (key - 1) * w`, from the key multiplier itself. Every other channel is left as `base`.
pub fn add(base: &Channels, keys: &[Local], w: Fx, sat: &mut Sat) -> Channels {
    let mut out = base.clone();
    for (local, key) in out.locals.iter_mut().zip(keys) {
        for channel in CHANNELS {
            let (b, k) = (channel_of(local, channel), channel_of(key, channel));
            *channel_mut(local, channel) = if multiplies(channel) {
                b.mul_sat_c(mix_fx(Fx::ONE, k, w, sat), sat)
            } else {
                b.add_sat_c(mix_fx(Fx::ZERO, k, w, sat), sat)
            };
        }
    }
    out
}
