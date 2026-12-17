//! Rule 27: a skeleton's state hash covers the data fingerprint, the instance, the tick rate, the skin set, the
//! full `AnimState`, IK targets, overrides and flips. The pose is derived, so it is not hashed.

use crate::skeleton::Skeleton;
use crate::state::{Blend, Entry, Track};
use game::{HashState, StateHasher};

pub(crate) fn write_len(h: &mut StateHasher, n: usize) {
    h.write_u32(n as u32);
}

pub(crate) fn write_str(h: &mut StateHasher, s: &str) {
    write_len(h, s.len());
    for chunk in s.as_bytes().chunks(4) {
        let mut word = [0u8; 4];
        word[..chunk.len()].copy_from_slice(chunk);
        h.write_u32(u32::from_le_bytes(word));
    }
}

fn write_entry(h: &mut StateHasher, e: Option<&Entry>) {
    let Some(e) = e else {
        h.write_u32(0);
        return;
    };
    h.write_u32(1);
    h.write_u32(e.animation.index() as u32);
    for v in [e.start, e.mix_ticks, e.delay, e.queued_at] {
        h.write_u32(v);
    }
    h.write_fx(e.speed);
    h.write_fx(e.weight);
    let flags = [e.looping, e.blend == Blend::Add, e.start_events_owed];
    flags.iter().for_each(|f| h.write_u32(u32::from(*f)));
}

fn write_track(h: &mut StateHasher, t: &Track) {
    write_entry(h, t.current.as_ref());
    write_entry(h, t.previous.as_ref());
    write_len(h, t.queue.len());
    t.queue.iter().for_each(|e| write_entry(h, Some(e)));
    h.write_u32(t.mix_start);
    h.write_u32(t.mix_ticks);
}

impl HashState for Skeleton {
    fn hash(&self, h: &mut StateHasher) {
        let fingerprint = self.data.data().fingerprint;
        h.write_u32(fingerprint as u32);
        h.write_u32((fingerprint >> 32) as u32);
        h.write_u32(self.instance);
        h.write_u32(self.tick_rate);
        write_len(h, self.skins.len());
        self.skins
            .iter()
            .for_each(|s| h.write_u32(s.index() as u32));
        h.write_u32(self.anim.now);
        write_len(h, self.anim.tracks.len());
        self.anim.tracks.iter().for_each(|t| write_track(h, t));
        write_len(h, self.ik_targets.len());
        for target in &self.ik_targets {
            h.write_u32(u32::from(target.is_some()));
            if let Some(p) = target {
                h.write_fx(p.x);
                h.write_fx(p.y);
            }
        }
        write_len(h, self.slot_overrides.len());
        for (slot, name) in &self.slot_overrides {
            h.write_u32(slot.index() as u32);
            h.write_u32(u32::from(name.is_some()));
            write_str(h, name.as_deref().unwrap_or(""));
        }
        h.write_u32(u32::from(self.flip_x) | u32::from(self.flip_y) << 1);
    }
}
