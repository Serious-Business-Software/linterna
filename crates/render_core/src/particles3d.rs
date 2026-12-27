//! A cloud of particles as the instances a graphics card draws: blended between ticks, thinned for a slower one, and
//! put in order.

use crate::frame3d::{fx_f, rel_lerp, vec_f};
use fixed::{Fx, Vec3Fx, WorldPos3, mix32};
use game::d3::*;

/// The pixels along a side of each built-in shape, all in one texture array: page 0 is the soft dot, then come
/// [`PUFFS`] puffs and [`FLAMES`] flames.
pub const SHAPE_SIZE: u16 = 64;
pub const PUFFS: u32 = 4;
pub const FLAMES: u32 = 4;
/// However few particles a level of detail draws, a cloud keeps about this many.
const KEPT: f32 = 32.0;

/// One particle on the graphics card.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct ParticleInstance3d {
    /// Its middle relative to the camera, then half its width.
    pub place: [f32; 4],
    /// Half the way a streak reaches, then the angle in radians.
    pub axis: [f32; 4],
    /// The colour in sRGB and its alpha.
    pub color: [u8; 4],
    /// Its picture in pixels: left, top, width and height.
    pub rect: [u16; 4],
    pub page: u32,
}

/// One [`DrawItem3d::Particles`] of a frame. Its instances are made by [`ParticleBatch3d::instances`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParticleBatch3d {
    pub draw_id: u32,
    pub item_index: u32,
    /// The same cloud's place in the previous list, when there is one to blend with.
    pub previous: Option<u32>,
    /// How far the picture is from the previous tick to the current one, from 0 to 1.
    pub blend: f32,
    /// The cloud's origin relative to the camera, blended between the ticks.
    pub origin: [f32; 3],
    /// Its current origin relative to the camera, for particles with nothing to blend with.
    pub here: [f32; 3],
    /// The soft floor's height relative to the camera, and the distance over which particles fade.
    pub floor: Option<[f32; 2]>,
    /// The mean depth of its particles, for the order among the see-through items.
    pub cam_space_z: f32,
}

fn cloud(list: &DrawList3d, index: u32) -> Option<&ParticleCloud3d> {
    match &list.items().get(index as usize)?.2 {
        DrawItem3d::Particles { cloud } => Some(cloud),
        _ => None,
    }
}

impl ParticleBatch3d {
    /// The batch of item `index` of the current list, or [`None`] when it is not a cloud with particles in it.
    pub(crate) fn new(
        [previous, current]: [&DrawList3d; 2],
        [from_eye, eye]: [WorldPos3; 2],
        index: usize,
        blend: f32,
        depth: impl Fn([f32; 3]) -> f32,
    ) -> Option<ParticleBatch3d> {
        let now = cloud(current, index as u32).filter(|c| !c.particles.is_empty())?;
        let (draw_id, snapped, _) = current.items()[index];
        let same = |(id, _, item): &(u32, bool, DrawItem3d)| {
            *id == draw_id && matches!(item, DrawItem3d::Particles { .. })
        };
        let found = previous.items().iter().position(same).map(|n| n as u32);
        let found = found.filter(|_| !snapped);
        let before = found.and_then(|n| cloud(previous, n));
        let before = before.filter(|c| c.stamp == now.stamp);
        let relative = |from, to| rel_lerp(from_eye, from, eye, to, blend);
        let origin = relative(before.map_or(now.origin, |c| c.origin), now.origin);
        let height = |h| WorldPos3::from_units(Fx::ZERO, h, Fx::ZERO);
        let floor = now.soft_floor.map(|[h, soft]| {
            let from = before.and_then(|c| c.soft_floor).map_or(h, |f| f[0]);
            [relative(height(from), height(h))[1], fx_f(soft)]
        });
        let mut sum = [0i64; 3];
        for p in &now.particles {
            let offset = [p.offset.x, p.offset.y, p.offset.z];
            (0..3).for_each(|i| sum[i] += i64::from(offset[i].0));
        }
        let scale = 65_536.0 * now.particles.len() as f64;
        let middle = [0, 1, 2].map(|i| origin[i] + (sum[i] as f64 / scale) as f32);
        Some(ParticleBatch3d {
            draw_id,
            item_index: index as u32,
            previous: before.and(found),
            blend,
            origin,
            here: relative(now.origin, now.origin),
            floor,
            cam_space_z: depth(middle),
        })
    }

    /// Adds the particles to draw to `out`, the farthest first where the order shows, and returns what to multiply
    /// their light by. `backward` points from the picture to the camera. `keep` is the share of the particles to
    /// draw, from 0 to 1: the rest are left out for as long as they live, and those drawn are made stronger to match.
    pub fn instances(
        &self,
        [previous, current]: [&DrawList3d; 2],
        backward: [f32; 3],
        keep: f32,
        out: &mut Vec<ParticleInstance3d>,
    ) -> f32 {
        let Some(now) = cloud(current, self.item_index) else {
            return 1.0;
        };
        let before = self.previous.and_then(|n| cloud(previous, n));
        let mut before = before.map_or(&[][..], |c| &c.particles).iter().peekable();
        let keep = keep.max(KEPT / now.particles.len() as f32).min(1.0);
        // The particles nearest to being left out are faint, so none pops as the number alive changes.
        let faint = 0.5 * keep * (1.0 - keep);
        let gain = 1.0 / (keep - faint * 0.5);
        let add = now.blend == ParticleBlend3d::Add;
        let streak = now.look.follows_movement() && now.sprite.is_none();
        let stretch = if streak { fx_f(now.stretch) * 0.5 } else { 0.0 };
        let t = self.blend;
        let mix = |a: f32, b: f32| a + (b - a) * t;
        let mix3 = |a: Vec3Fx, b: Vec3Fx| {
            let (a, b) = (vec_f(a), vec_f(b));
            [0, 1, 2].map(|i| mix(a[i], b[i]))
        };
        let start = out.len();
        let mut order = Vec::with_capacity(now.particles.len());
        for p in &now.particles {
            while before.next_if(|b| b.serial < p.serial).is_some() {}
            let twin = before.next_if(|b| b.serial == p.serial);
            let rank = (mix32(p.serial as u32 ^ 0x6D2B_79F5) >> 8) as f32 / 16_777_216.0;
            if rank >= keep || (twin.is_none() && p.born.is_some_and(|born| t < fx_f(born))) {
                continue;
            }
            let b = twin.unwrap_or(p);
            let velocity = mix3(b.velocity, p.velocity);
            let place = if twin.is_some() {
                let offset = mix3(b.offset, p.offset);
                [0, 1, 2].map(|i| self.origin[i] + offset[i])
            } else {
                let ahead = if p.born.is_some() { 1.0 - t } else { 0.0 };
                let offset = vec_f(p.offset);
                [0, 1, 2].map(|i| self.here[i] + offset[i] - velocity[i] * ahead)
            };
            let byte = |a: u8, b: u8| mix(f32::from(a), f32::from(b));
            let mut alpha = byte(b.color.a, p.color.a) / 255.0;
            if keep < 1.0 {
                alpha *= ((keep - rank) / faint).min(1.0);
                if !add {
                    alpha = 1.0 - (1.0 - alpha).powf(gain);
                }
            }
            let turn = b.angle.shortest_delta(p.angle) as f32 * t;
            let angle = (b.angle.0 as f32 + turn) * (std::f32::consts::TAU / 4_294_967_296.0);
            let [x, y, z] = velocity.map(|v| v * stretch);
            // A flame stands on its particle, where a streak has its particle in the middle.
            let stand = f32::from(u8::from(now.look == ParticleLook3d::Flame && streak));
            let (rect, page) = picture(now, p);
            if !add {
                let depth = (0..3).map(|i| backward[i] * place[i]).sum::<f32>();
                order.push(sort_key(depth, out.len() - start));
            }
            out.push(ParticleInstance3d {
                place: [
                    place[0] + x * stand,
                    place[1] + y * stand,
                    place[2] + z * stand,
                    mix(fx_f(b.width), fx_f(p.width)) * 0.5,
                ],
                axis: [x, y, z, angle],
                color: [
                    byte(b.color.r, p.color.r).round() as u8,
                    byte(b.color.g, p.color.g).round() as u8,
                    byte(b.color.b, p.color.b).round() as u8,
                    (alpha * 255.0).round() as u8,
                ],
                rect,
                page,
            });
        }
        if !add {
            order.sort_unstable();
            let unsorted = out.split_off(start);
            out.extend(order.iter().map(|key| unsorted[*key as u32 as usize]));
        }
        if add { gain } else { 1.0 }
    }
}

/// The part of the texture a particle draws, and its page.
fn picture(cloud: &ParticleCloud3d, p: &ParticleDraw3d) -> ([u16; 4], u32) {
    if let Some(sprite) = cloud.sprite {
        let found = sprite.rect(p.frame);
        return found.map_or(([0, 0, 1, 1], 0), |r| {
            ([r.x, r.y, r.w, r.h], u32::from(r.page))
        });
    }
    let page = match cloud.look {
        ParticleLook3d::Puff => 1 + (mix32(p.serial as u32) % PUFFS),
        ParticleLook3d::Flame => 1 + PUFFS + (mix32(p.serial as u32) % FLAMES),
        ParticleLook3d::Soft | ParticleLook3d::Streak => 0,
    };
    ([0, 0, SHAPE_SIZE, SHAPE_SIZE], page)
}

/// Sorts by `depth`, the lowest first, then by `index`, which is its low half.
fn sort_key(depth: f32, index: usize) -> u64 {
    let bits = depth.to_bits();
    let ordered = if bits >> 31 == 1 {
        !bits
    } else {
        bits | 1 << 31
    };
    u64::from(ordered) << 32 | index as u64
}
