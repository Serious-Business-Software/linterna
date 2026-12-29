//! The way out of the ground, for what was buried.

use crate::field::Field3;
use alloc::vec::Vec;
use core::cmp::Reverse;
use fixed::{Aabb3, Fx, Vec3Fx};
use geom3d::closest_on_triangle;

/// How many cells away a surface is looked for. What is deeper goes up.
const MOST: i32 = 32;

impl Field3 {
    /// The shortest way from a point in the ground to its surface, one long, and how far that is. `None` for a point
    /// in the air, and for every point outside the box of the field, whose sides are open.
    ///
    /// The triangles of the surface decide what is inside, so a point just above a sharp ridge is outside. A way to a
    /// level floor counts as a quarter shorter than it is, and one to a ceiling as a quarter longer: what lies half way between a cave
    /// and the sky goes up. If there is no surface within 32 cells the answer is that far up.
    pub fn way_out(&self, p: Vec3Fx) -> Option<(Vec3Fx, Fx)> {
        let cell = self.base.def.cell.size();
        let near = self.distance(p);
        if near >= cell {
            return None;
        }
        let mut tris = Vec::new();
        let mut look = |half: Fx| {
            tris.clear();
            let area = Aabb3::from_center_half_extents(p, Vec3Fx::splat(half));
            self.faces_in(area, &mut tris);
            let ways = tris.iter().map(|tri| {
                let way = closest_on_triangle(p, tri.points, [false; 3]).0.sub_sat(p);
                (way, tri.normal, way.dot(tri.normal))
            });
            ways.collect::<Vec<_>>()
        };
        if near > cell.neg() {
            // Close to the surface the nearest triangle knows the side. Of those that meet in the nearest point, it is
            // the one that is faced the most, and of two sides without anything between them the front.
            let by_way = |(way, _, off): &(Vec3Fx, Vec3Fx, Fx)| {
                (way.length(), Reverse(off.abs()), *off > Fx::ZERO)
            };
            let first = look(cell.add_sat(cell)).into_iter().min_by_key(by_way);
            if first.map_or(near >= Fx::ZERO, |(.., off)| off <= Fx::ZERO) {
                return None;
            }
        }
        let mut half = Fx(cell.0 * 4);
        loop {
            let ways = look(half).into_iter().filter(|(.., off)| *off >= Fx::ZERO);
            let known = ways.map(|(way, normal, _)| {
                let far = way.length();
                let out = if far <= Fx(8) {
                    normal
                } else {
                    way.normalize_or_zero()
                };
                let counts = far.sub_sat(Fx(far.mul_sat(normal.y).0 / 4));
                (counts, out, far)
            });
            let best = known.min_by_key(|(counts, ..)| *counts);
            let last = half.0 >= cell.0 * MOST;
            match best {
                // Nothing outside of the box that was looked at can count as less than this.
                Some((counts, out, far)) if last || counts.0 <= half.0 / 4 * 3 => {
                    return Some((out, far));
                }
                None if last => return Some((Vec3Fx::Y, half)),
                _ => half = Fx(half.0 * 2),
            }
        }
    }
}
