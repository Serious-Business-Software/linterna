//! `Skeleton::pose` (rules 11 and 15): the setup pose, each track's entry over the tracks below it, then world
//! transforms in bone order. IK and flips come later in rule 15's order.

use crate::blend::replace;
use crate::skeleton::Skeleton;
use crate::timeline::{Channels, Deform, SlotPose};
use fixed::{Affine, Sat};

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
    /// The animated channels at `now`: the setup pose with every track applied in order (rule 15).
    pub fn channels(&self, sat: &mut Sat) -> Channels {
        let data = self.data().data();
        let now = self.anim().now;
        let mut base = data.setup_channels();
        for entry in self.anim().tracks.iter().filter_map(|t| t.current.as_ref()) {
            let Some(animation) = data.animations.get(entry.animation.index()) else {
                continue;
            };
            let time = entry.time_us(now, animation.duration_us, self.tick_rate());
            let mut target = base.clone();
            animation.apply(data, time, &mut target, sat);
            base = replace(&base, &target, entry.weight, sat);
        }
        base
    }

    /// The pose at `now` (rule 11). Pure; one full evaluation, so a tick that reads several bones calls it once.
    pub fn pose(&self) -> Pose {
        let mut sat = Sat::default();
        let ch = self.channels(&mut sat);
        let bones = self.data().data().world(&ch.locals, &mut sat);
        Pose {
            bones,
            slots: ch.slots,
            draw_order: ch.draw_order,
            deforms: ch.deforms,
            saturations: sat.0,
        }
    }
}
