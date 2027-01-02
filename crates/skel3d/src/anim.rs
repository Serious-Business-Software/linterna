use crate::data::{Bone3dId, Clip3dId, SkeletonData3d};
use crate::timeline::{BoneTrs3d, Event3dId};
use fixed::{Fx, QuatFx, Vec3Fx};
use game::StateHasher;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LayerBlend3d {
    #[default]
    Replace,
    Additive,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FiredEvent3d {
    pub event: Event3dId,
    pub track: u8,
    pub clip: Clip3dId,
    pub time_us: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pose3dEval {
    pub local: Vec<BoneTrs3d>,
    #[serde(with = "crate::data::fx_vec_serde")]
    pub morphs: Vec<Fx>,
    #[serde(default)]
    pub(crate) parents: Vec<Option<Bone3dId>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct ActiveClip {
    clip: Clip3dId,
    ticks: u64,
    time_us: u64,
    looped: bool,
    start_pending: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct TrackSlot {
    blend: LayerBlend3d,
    weight_q16: i32,
    bone_mask: u64,
    /// A bit for each bone from the 65th on. Empty when the mask alone says which of them move: all or none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    more_bones: Vec<u64>,
    current: Option<ActiveClip>,
    prev: Option<ActiveClip>,
    mix_elapsed: u32,
    mix_ticks: u32,
}

impl TrackSlot {
    fn init() -> Self {
        Self {
            blend: LayerBlend3d::Replace,
            weight_q16: Fx::ONE.0,
            bone_mask: u64::MAX,
            more_bones: Vec::new(),
            current: None,
            prev: None,
            mix_elapsed: 0,
            mix_ticks: 0,
        }
    }

    fn moves(&self, bone: usize) -> bool {
        let bit = |word: u64| word >> (bone % 64) & 1 == 1;
        match (bone / 64).checked_sub(1) {
            None => bit(self.bone_mask),
            Some(_) if self.more_bones.is_empty() => self.bone_mask == u64::MAX,
            Some(word) => self.more_bones.get(word).copied().is_some_and(bit),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnimState3d {
    tracks: BTreeMap<u8, TrackSlot>,
}

impl AnimState3d {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn play(&mut self, track: u8, clip: impl Into<Clip3dId>, looped: bool) {
        self.crossfade(track, clip, 0, looped);
    }

    pub fn crossfade(&mut self, track: u8, clip: impl Into<Clip3dId>, mix: u32, looped: bool) {
        let next = ActiveClip {
            clip: clip.into(),
            ticks: 0,
            time_us: 0,
            looped,
            start_pending: true,
        };
        let s = self.tracks.entry(track).or_insert_with(TrackSlot::init);
        if mix == 0 || s.current.is_none() {
            (s.current, s.prev, s.mix_elapsed, s.mix_ticks) = (Some(next), None, 0, 0);
        } else {
            (s.prev, s.current, s.mix_elapsed, s.mix_ticks) =
                (s.current.take(), Some(next), 0, mix);
        }
    }

    pub fn set_layer_blend(&mut self, track: u8, blend: LayerBlend3d, weight: Fx) {
        let s = self.tracks.entry(track).or_insert_with(TrackSlot::init);
        s.blend = blend;
        s.weight_q16 = weight.0.clamp(0, Fx::ONE.0);
    }

    /// Which bones the track moves: bit 0 is bone 0. Of a skeleton with more than 64, the bones past those move with a mask
    /// of all ones, which is what a track has at first, and stay still with any other. [`Self::set_track_bones`] can name
    /// them.
    pub fn set_track_mask(&mut self, track: u8, mask: u64) {
        let s = self.tracks.entry(track).or_insert_with(TrackSlot::init);
        (s.bone_mask, s.more_bones) = (mask, Vec::new());
    }

    /// The bones that the track moves, in any order, for a skeleton of any size.
    pub fn set_track_bones(&mut self, track: u8, bones: impl IntoIterator<Item = Bone3dId>) {
        let mut words = vec![0u64];
        for Bone3dId(bone) in bones {
            let (word, bit) = (usize::from(bone / 64), bone % 64);
            if word >= words.len() {
                words.resize(word + 1, 0);
            }
            words[word] |= 1 << bit;
        }
        let mask = words.remove(0);
        if words.is_empty() && mask == u64::MAX {
            // Without this it would mean every bone.
            words.push(0);
        }
        let s = self.tracks.entry(track).or_insert_with(TrackSlot::init);
        (s.bone_mask, s.more_bones) = (mask, words);
    }

    pub fn stop(&mut self, track: u8) {
        self.tracks.remove(&track);
    }

    pub fn step(&mut self, rig: &SkeletonData3d, tick_rate: u32, out: &mut Vec<FiredEvent3d>) {
        let hz = u64::from(tick_rate.max(1));
        for (&tid, slot) in &mut self.tracks {
            if let Some(ref mut cur) = slot.current {
                advance_clip(cur, rig, tid, hz, Some(out));
            }
            if let Some(ref mut prev) = slot.prev {
                advance_clip(prev, rig, tid, hz, None);
            }
            if slot.mix_ticks > 0 {
                slot.mix_elapsed += 1;
                if slot.mix_elapsed >= slot.mix_ticks {
                    (slot.prev, slot.mix_elapsed, slot.mix_ticks) = (None, 0, 0);
                }
            }
        }
    }

    pub fn evaluate(&self, rig: &SkeletonData3d) -> Pose3dEval {
        let mut pose = rig.setup_pose_eval();
        self.apply_onto(rig, &mut pose);
        pose
    }

    /// Applies all active tracks (respecting crossfades, layer weights, bone masks and additive
    /// blending) onto an existing base pose, such as one produced by a blend space or graph.
    pub fn apply_onto(&self, rig: &SkeletonData3d, pose: &mut Pose3dEval) {
        let rest_local = rig.rest_local_trs();
        let mut rest_morphs = rig.default_morph_weights().to_vec();
        rest_morphs.resize(rig.morph_count(), Fx::ZERO);
        let sample = |ac: ActiveClip| {
            let (mut l, mut m) = (rest_local.clone(), rest_morphs.clone());
            if let Some(c) = rig.clip(ac.clip) {
                c.sample(ac.time_us, &mut l, &mut m);
            }
            (l, m)
        };
        for slot in self.tracks.values() {
            let Some(cur) = slot.current else { continue };
            let (mut tl, mut tm) = sample(cur);
            if let Some(prev) = slot.prev
                && slot.mix_ticks > 0
            {
                let (pl, pm) = sample(prev);
                let a = Fx(
                    ((i64::from(slot.mix_elapsed) << 16) / i64::from(slot.mix_ticks))
                        .clamp(0, 65_536) as i32,
                );
                tl.iter_mut()
                    .zip(&pl)
                    .for_each(|(d, s)| *d = blend_trs(*s, *d, a));
                tm.iter_mut()
                    .zip(&pm)
                    .for_each(|(d, &s)| *d = s.add_sat(d.sub_sat(s).mul_sat(a)));
            }
            let w = Fx(slot.weight_q16);
            for (bi, (dst, src)) in pose.local.iter_mut().zip(&tl).enumerate() {
                if !slot.moves(bi) {
                    continue;
                }
                match slot.blend {
                    LayerBlend3d::Replace => *dst = blend_trs(*dst, *src, w),
                    LayerBlend3d::Additive => {
                        let r = &rest_local[bi];
                        dst.pos = dst.pos.add_sat(src.pos.sub_sat(r.pos).scale_sat(w));
                        dst.scale = dst.scale.add_sat(src.scale.sub_sat(r.scale).scale_sat(w));
                        dst.rot = dst
                            .rot
                            .mul(QuatFx::IDENTITY.slerp(r.rot.conjugate().mul(src.rot), w));
                    }
                }
            }
            for (k, (dst, &src)) in pose.morphs.iter_mut().zip(&tm).enumerate() {
                let base = if matches!(slot.blend, LayerBlend3d::Replace) {
                    *dst
                } else {
                    rest_morphs[k]
                };
                *dst = dst.add_sat(src.sub_sat(base).mul_sat(w));
            }
        }
    }

    pub fn hash_into(&self, h: &mut StateHasher) {
        h.write_u32(self.tracks.len() as u32);
        for (&id, s) in &self.tracks {
            h.write_u32(
                u32::from(id) | (u32::from(matches!(s.blend, LayerBlend3d::Additive)) << 8),
            );
            h.write_i32(s.weight_q16);
            h.write_u32((s.bone_mask >> 32) as u32);
            h.write_u32(s.bone_mask as u32);
            h.write_u32(s.mix_elapsed);
            h.write_u32(s.mix_ticks);
            let more = !s.more_bones.is_empty();
            h.write_u32(
                u32::from(s.current.is_some())
                    | (u32::from(s.prev.is_some()) << 1)
                    | (u32::from(more) << 2),
            );
            if more {
                h.write_u32(s.more_bones.len() as u32);
                for word in &s.more_bones {
                    h.write_u32((word >> 32) as u32);
                    h.write_u32(*word as u32);
                }
            }
            for a in [s.current, s.prev].into_iter().flatten() {
                h.write_u32(u32::from(a.clip.0));
                for v in [a.ticks, a.time_us] {
                    h.write_u32((v >> 32) as u32);
                    h.write_u32(v as u32);
                }
                h.write_u32(u32::from(a.looped) | (u32::from(a.start_pending) << 1));
            }
        }
    }
}

pub(crate) fn blend_trs(a: BoneTrs3d, b: BoneTrs3d, t: Fx) -> BoneTrs3d {
    let lv = |x: Vec3Fx, y: Vec3Fx| x.add_sat(y.sub_sat(x).scale_sat(t));
    BoneTrs3d {
        pos: lv(a.pos, b.pos),
        rot: a.rot.slerp(b.rot, t),
        scale: lv(a.scale, b.scale),
    }
}

fn advance_clip(
    ac: &mut ActiveClip,
    rig: &SkeletonData3d,
    track: u8,
    hz: u64,
    out: Option<&mut Vec<FiredEvent3d>>,
) {
    let Some(clip) = rig.clip(ac.clip) else {
        return;
    };
    let (dur, t0) = (clip.duration_us, ac.ticks.saturating_mul(1_000_000) / hz);
    ac.ticks = ac.ticks.saturating_add(1);
    let t1 = ac.ticks.saturating_mul(1_000_000) / hz;
    let start_ok = std::mem::replace(&mut ac.start_pending, false);
    let (next_t, lo, hi, wrap_hi) = if dur == 0 {
        (0, u64::MAX, 0, None)
    } else if ac.looped {
        let end = (t0 % dur) + (t1 - t0);
        (t1 % dur, t0 % dur, end, (end >= dur).then_some(end % dur))
    } else {
        let clamped = t1.min(dur);
        (clamped, t0.min(dur), clamped, None)
    };
    if let Some(evs) = out {
        for e in &clip.events {
            if (start_ok && e.time_us == 0) || (e.time_us > lo && e.time_us <= hi) {
                evs.push(FiredEvent3d {
                    event: e.event,
                    track,
                    clip: ac.clip,
                    time_us: e.time_us,
                });
            }
        }
        if let Some(wh) = wrap_hi {
            for e in &clip.events {
                if e.time_us <= wh {
                    evs.push(FiredEvent3d {
                        event: e.event,
                        track,
                        clip: ac.clip,
                        time_us: e.time_us,
                    });
                }
            }
        }
    }
    ac.time_us = next_t;
}
