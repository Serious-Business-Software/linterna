//! `Skeleton::pose` (rules 11 and 15): the setup pose, each track's entry over the tracks below it, the game's slot
//! overrides, world transforms in bone order, IK constraints in data order, then the flips.

use crate::blend::{add, replace};
use crate::skeleton::Skeleton;
use crate::state::{Blend, Entry};
use crate::timeline::{Channels, Deform, SlotPose};
use fixed::{Affine, Fx, Sat};

/// Everything derived at one tick: bone world transforms in skeleton space, each slot's attachment and colour, the
/// draw order, each slot's deform, and how many values saturated on the way (rule 7).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pose {
    pub bones: Vec<Affine>,
    pub slots: Vec<SlotPose>,
    pub draw_order: Vec<u16>,
    pub deforms: Vec<Option<Deform>>,
    pub saturations: u32,
}

impl Skeleton {
    /// The animated channels at `now`: the setup pose with every track applied in order (rules 14, 15).
    pub fn channels(&self, sat: &mut Sat) -> Channels {
        let now = self.anim().now;
        let mut base = self.data().data().setup_channels();
        for track in &self.anim().tracks {
            let current = self.result(&base, track.current.as_ref(), sat);
            base = match &track.previous {
                Some(previous)
                    if track.mix_ticks > 0
                        && now < track.mix_start.saturating_add(track.mix_ticks) =>
                {
                    let gone = i128::from(now.saturating_sub(track.mix_start)) * 65536;
                    let r = Fx((gone / i128::from(track.mix_ticks)) as i32);
                    let previous = self.result(&base, Some(previous), sat);
                    replace(&previous, &current, r, sat)
                }
                _ => current,
            };
        }
        base
    }

    /// One entry's result over `base` (rule 14): `base` itself for no entry.
    fn result(&self, base: &Channels, entry: Option<&Entry>, sat: &mut Sat) -> Channels {
        let data = self.data().data();
        let Some((entry, animation)) =
            entry.and_then(|e| Some((e, data.animations.get(e.animation.index())?)))
        else {
            return base.clone();
        };
        let time = entry.time_us(self.anim().now, animation.duration_us, self.tick_rate());
        match entry.blend {
            Blend::Replace => {
                let mut target = base.clone();
                let skins = self.skin_indices();
                animation.apply_for(data, time, &mut target, Some(&skins), sat);
                replace(base, &target, entry.weight, sat)
            }
            Blend::Add => {
                let keys = animation.bone_keys(data.bones.len(), time, sat);
                add(base, &keys, entry.weight, sat)
            }
        }
    }

    /// The pose at `now` (rule 11). Pure; one full evaluation, so a tick that reads several bones calls it once.
    pub fn pose(&self) -> Pose {
        let mut sat = Sat::default();
        let mut ch = self.channels(&mut sat);
        let data = self.data().data();
        for (slot, name) in self.overrides() {
            if let Some(pose) = ch.slots.get_mut(slot.index()) {
                pose.attachment = name.clone();
            }
        }
        // Intermediate world transforms are recomputed after each constraint; only the final pass counts.
        let mut scratch = Sat::default();
        for i in 0..data.ik.len() {
            let world = data.world(&ch.locals, &mut scratch);
            let target = self.ik_target(i, &world, &mut sat);
            data.solve_ik(i, ch.ik[i], target, &world, &mut ch.locals, &mut sat);
        }
        let mut bones = data.world(&ch.locals, &mut sat);
        if self.flip() != Affine::IDENTITY {
            let flip = self.flip();
            bones
                .iter_mut()
                .for_each(|b| *b = flip.then_c(*b, &mut sat));
        }
        Pose {
            bones,
            slots: ch.slots,
            draw_order: ch.draw_order,
            deforms: ch.deforms,
            saturations: sat.0,
        }
    }
}
