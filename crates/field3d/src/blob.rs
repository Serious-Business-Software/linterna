//! [`Blob3`]: a soft body of balls and capsules that melt together, such as a slime.

use crate::raw;
use crate::shape::Shape3;
use alloc::vec::Vec;
use core::fmt;
use fixed::{Aabb3, Fx, Ray3, RayHit3, Sat, Vec3Fx};
use serde::{Deserialize, Serialize};

/// A ball or a capsule of a [`Blob3`]. A ball is a capsule whose ends are in one place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BlobPart3 {
    #[serde(with = "raw::vec3")]
    pub from: Vec3Fx,
    #[serde(with = "raw::vec3")]
    pub to: Vec3Fx,
    #[serde(with = "raw::blend")]
    pub radius: Fx,
    #[serde(default)]
    pub material: u8,
}

/// [`Blob3::ball`] or [`Blob3::capsule`] was asked for more than [`Blob3::MOST_PARTS`] parts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlobFull3;

impl fmt::Display for BlobFull3 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "a blob has at most {} parts", Blob3::MOST_PARTS)
    }
}

impl core::error::Error for BlobFull3 {}

/// Up to 32 balls and capsules whose surfaces melt together where they are near. Their places are in metres from the
/// middle of the blob, wherever that is and however it is turned, so a blob that only moves stays equal.
///
/// It is a small value: make it from the bodies of a creature whenever it is asked for. Its numbers are saved as those
/// of a [`Shape3`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Saved", into = "Saved")]
pub struct Blob3 {
    blend: Fx,
    parts: Vec<BlobPart3>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Saved {
    #[serde(with = "raw::blend")]
    blend: Fx,
    parts: Vec<BlobPart3>,
}

impl TryFrom<Saved> for Blob3 {
    type Error = BlobFull3;

    fn try_from(Saved { blend, parts }: Saved) -> Result<Blob3, BlobFull3> {
        match parts.len() <= Blob3::MOST_PARTS {
            true => Ok(Blob3 { blend, parts }),
            false => Err(BlobFull3),
        }
    }
}

impl From<Blob3> for Saved {
    fn from(Blob3 { blend, parts }: Blob3) -> Saved {
        Saved { blend, parts }
    }
}

impl Blob3 {
    pub const MOST_PARTS: usize = 32;

    /// A blob without parts, whose parts melt together over about the distance `blend`. Zero leaves a crease.
    pub fn new(blend: Fx) -> Blob3 {
        let (blend, parts) = (blend.max(Fx::ZERO), Vec::new());
        Blob3 { blend, parts }
    }

    pub fn ball(&mut self, at: Vec3Fx, radius: Fx, material: u8) -> Result<(), BlobFull3> {
        self.capsule(at, at, radius, material)
    }

    /// A line from one place to another, thick all around.
    pub fn capsule(
        &mut self,
        from: Vec3Fx,
        to: Vec3Fx,
        radius: Fx,
        material: u8,
    ) -> Result<(), BlobFull3> {
        if self.parts.len() == Blob3::MOST_PARTS {
            return Err(BlobFull3);
        }
        let radius = radius.max(Fx::ZERO);
        self.parts.push(BlobPart3 {
            from,
            to,
            radius,
            material,
        });
        Ok(())
    }

    pub fn parts(&self) -> &[BlobPart3] {
        &self.parts
    }

    pub fn blend(&self) -> Fx {
        self.blend
    }

    /// The same solid as a shape: to dig with, or to make a mesh of. `None` without parts.
    pub fn shape(&self) -> Option<Shape3> {
        let part = |p: &BlobPart3| Shape3::capsule(p.from, p.to, p.radius).made_of(p.material);
        self.parts
            .iter()
            .map(part)
            .reduce(|all, part| all.union(part, self.blend))
    }

    /// A box that holds all of it, or `None` without parts.
    pub fn bounds(&self) -> Option<Aabb3> {
        self.bounds_with(&mut Sat::default())
    }

    /// Gives the bounds when the blob has parts and the expanded box fits in fixed point.
    pub fn checked_bounds(&self) -> Option<Aabb3> {
        let mut sat = Sat::default();
        let bounds = self.bounds_with(&mut sat)?;
        (sat.0 == 0).then_some(bounds)
    }

    fn bounds_with(&self, sat: &mut Sat) -> Option<Aabb3> {
        // Two parts melt outward by at most a quarter of the blend, and any number of them by less than all of it.
        let (others, blend) = (self.parts.len().saturating_sub(1), self.blend.0);
        let out = Fx(blend.min((blend / 4 + 1).saturating_mul(others as i32)));
        let around = |p: &BlobPart3| {
            let ends = Aabb3::from_points(&[p.from, p.to])?;
            let reach = p.radius.add_sat_c(out, sat);
            Some(Aabb3 {
                min: Vec3Fx::new(
                    ends.min.x.sub_sat_c(reach, sat),
                    ends.min.y.sub_sat_c(reach, sat),
                    ends.min.z.sub_sat_c(reach, sat),
                ),
                max: Vec3Fx::new(
                    ends.max.x.add_sat_c(reach, sat),
                    ends.max.y.add_sat_c(reach, sat),
                    ends.max.z.add_sat_c(reach, sat),
                ),
            })
        };
        self.parts.iter().filter_map(around).reduce(Aabb3::union)
    }

    /// How far a place is from the surface, below zero inside. Never more than the true distance.
    pub fn distance(&self, p: Vec3Fx) -> Fx {
        self.shape().map_or(Fx(i32::MAX), |shape| shape.distance(p))
    }

    /// Where a ray meets the blob. The ray starts in metres from the middle of the blob and goes the way the blob is
    /// not turned, like its parts. One that starts inside meets it at once. The place is right to about a millimetre,
    /// or a 4,000th of the size of a very large blob.
    pub fn raycast(&self, ray: Ray3) -> Option<RayHit3> {
        let shape = self.shape()?;
        let bounds = self.bounds()?;
        let start = ray.intersect_aabb(bounds)?.toi;
        let size = bounds.max.sub_sat(bounds.min);
        let near = Fx(size.x.max(size.y).max(size.z).0 >> 12).max(Fx(64));
        let mut room = Vec::new();
        let mut distance = |p| shape.sample(p, &mut room).0;
        let at = |t: i64| {
            let [x, y, z] = ray.dir_q30.map(|d| {
                Fx(((i64::from(d) * t) >> 30).clamp(i32::MIN.into(), i32::MAX.into()) as i32)
            });
            ray.origin.add_sat(Vec3Fx::new(x, y, z))
        };
        // A step as long as the distance never passes the surface. Past the box there is nothing more to meet.
        let (mut t, mut inside) = (i64::from(start.0), true);
        while t <= i64::from(ray.max_dist.0) && inside {
            let point = at(t);
            let d = distance(point);
            if d <= near {
                let step = near.0.saturating_mul(4);
                let mut slope = |by: [i32; 3]| {
                    let [x, y, z] = by.map(|v| Fx(v * step));
                    let by = Vec3Fx::new(x, y, z);
                    distance(point.add_sat(by)).sub_sat(distance(point.sub_sat(by)))
                };
                let out = Vec3Fx::new(slope([1, 0, 0]), slope([0, 1, 0]), slope([0, 0, 1]));
                // In the middle of the blob no way leads out sooner than another.
                let out = out.normalize_q30().unwrap_or(ray.dir_q30.map(|d| -d));
                let [x, y, z] = out.map(|d| Fx(d >> 14));
                let normal = Vec3Fx::new(x, y, z);
                let toi = Fx(t as i32);
                return Some(RayHit3 { toi, point, normal });
            }
            t += i64::from(d.0);
            inside = t == i64::from(start.0) || bounds.contains(at(t));
        }
        None
    }
}
