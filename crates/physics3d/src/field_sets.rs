//! Up to three sets of contacts between a shape and the ground, each with a direction of its own.
//!
//! A crate in the corner of a dug pit touches a floor and two walls of one collider. With a single set it would sink
//! into the others.

use crate::field_contacts::spread;
use crate::solver::tangents;
use crate::types::{Collider3dId, ColliderShape3d};
use crate::world::{ColliderRecord, FixedPhysics3d, Manifold3};
use fixed::{Fx, Vec3Fx};
use geom3d::{Contact3, Convex3};
use std::cmp::Reverse;
use std::collections::BTreeMap;

/// The sets of a pair after the first, by their number, 1 or 2. The first is where it is for every other pair.
pub(crate) type MoreSets = BTreeMap<(Collider3dId, Collider3dId, u8), Manifold3>;

/// The cosine of 25 degrees, about: what faces less far apart than this is one side of the ground.
const SAME: Fx = Fx(59_392);
/// The same of 3 degrees, for balls. They need one point for each direction, so there is nothing to put together.
const SAME_FOR_BALL: Fx = Fx(65_446);

pub(crate) fn is_ground(c: &ColliderRecord) -> bool {
    matches!(c.def.shape, ColliderShape3d::Field(_))
}

pub(crate) fn is_ball(c: &ColliderRecord) -> bool {
    matches!(c.def.shape, ColliderShape3d::Convex(Convex3::Sphere { .. }))
}

/// Puts contacts that face about the same way together. The deepest leads the first set, and the one that differs most
/// from those before leads the next. What is left joins the nearest set within 60 degrees.
pub(crate) fn sides(mut all: Vec<Contact3>, ball: bool) -> Vec<Vec<Contact3>> {
    all.sort_by_key(|c| Reverse(c.depth));
    let same = if ball { SAME_FOR_BALL } else { SAME };
    let mut leads: Vec<Vec3Fx> = all.first().map(|c| c.normal).into_iter().collect();
    while leads.len() < 3 {
        let near = |c: &Contact3| leads.iter().map(|n| n.dot(c.normal)).max();
        let other = all
            .iter()
            .filter(|c| near(c) < Some(same))
            .min_by_key(|c| near(c));
        let Some(normal) = other.map(|c| c.normal) else {
            break;
        };
        leads.push(normal);
    }
    let mut sets = vec![Vec::new(); leads.len()];
    for c in all {
        let near = leads.iter().map(|n| n.dot(c.normal)).enumerate();
        if let Some((set, dot)) = near.max_by_key(|(set, dot)| (*dot, Reverse(*set)))
            && dot >= Fx::ratio(1, 2)
        {
            sets[set].push(c);
        }
    }
    for (set, lead) in sets.iter_mut().zip(leads) {
        if ball {
            set.truncate(1);
        } else {
            *set = spread(std::mem::take(set), |n| n.dot(lead) >= same);
        }
    }
    sets
}

impl FixedPhysics3d {
    /// The sets of a pair as they were in the last tick, with their numbers.
    pub(crate) fn sets_of(
        &self,
        a: Collider3dId,
        b: Collider3dId,
    ) -> impl Iterator<Item = (u8, &Manifold3)> {
        let first = self.manifolds.get(&(a, b)).map(|m| (0, m));
        let more = self.more_sets.range((a, b, 1)..=(a, b, u8::MAX));
        first.into_iter().chain(more.map(|(key, m)| (key.2, m)))
    }

    /// The impulses of the nearest point of the last tick on the same side of the ground. The two along the ground are
    /// turned to the axes that belong to the new normal.
    pub(crate) fn old_impulses(
        &self,
        (a, b): (Collider3dId, Collider3dId),
        normal: Vec3Fx,
        point: Vec3Fx,
    ) -> (Fx, [Fx; 2]) {
        let same = self
            .sets_of(a, b)
            .filter(|(_, m)| m.normal.dot(normal) >= SAME);
        let points = same.flat_map(|(_, m)| m.points.iter().map(|p| (m.normal, p)));
        let far = points.map(|(n, p)| (p.point.sub_sat(point).length_sq_raw(), n, p));
        let near = far
            .filter(|(far, ..)| *far <= 1 << 24)
            .min_by_key(|(far, ..)| *far);
        let Some((_, old, p)) = near else {
            return (Fx::ZERO, [Fx::ZERO; 2]);
        };
        if old == normal {
            return (p.normal_impulse, p.tangent_impulse);
        }
        let [t1, t2] = tangents(old);
        let along = t1.scale_sat(p.tangent_impulse[0]);
        let along = along.add_sat(t2.scale_sat(p.tangent_impulse[1]));
        (p.normal_impulse, tangents(normal).map(|t| along.dot(t)))
    }
}
