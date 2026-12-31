//! How a cloth hangs now, and its tick (cloth contract, CLO-7, CLO-8, CLO-16 and CLO-22).

use crate::anim::Pose3dEval;
use crate::cloth::{ClothRig3d, Row};
use crate::cloth_net::{Net, Threads, V, inside};
use crate::collide::{Room, WorldCollider3d};
use crate::wind::Wind3d;
use fixed::{Affine3, Vec3Fx};
use game::StateHasher;
use game::d3::Pose3d;
use serde::{Deserialize, Serialize};

/// What a step of the cloth takes in besides the pose. The default has none of it.
#[derive(Clone, Copy, Debug, Default)]
pub struct ClothWorld3d<'a> {
    pub wind: Wind3d,
    /// What pushes the cloth in this tick besides the colliders on the character's own bones, in any order.
    pub colliders: &'a [ClothCollider3d],
}

/// A collider in the world, and a number that says which one it is from tick to tick, such as that of its entity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClothCollider3d {
    pub key: u64,
    pub shape: WorldCollider3d,
}

/// A place in the space of the skeleton and a way in a small step, both with 24 digits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Point {
    at: [i32; 3],
    speed: [i32; 3],
}

/// How the cloth of one character hangs now. It belongs in the game's state, one for each character.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClothState3d {
    started: bool,
    points: Vec<Point>,
    #[serde(skip)]
    room: Room<Threads>,
}

impl ClothState3d {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn hash_into(&self, h: &mut StateHasher) {
        h.write_u32(u32::from(self.started));
        h.write_u32(self.points.len() as u32);
        for p in &self.points {
            p.at.into_iter().chain(p.speed).for_each(|c| h.write_i32(c));
        }
    }
}

/// A place of the pose with 24 digits.
fn fine(v: Vec3Fx) -> V {
    inside([v.x, v.y, v.z].map(|c| i64::from(c.0) << 8))
}

/// Where `pose` has the start of the row and the end of each of its bones.
fn goals(row: &Row, pose: &Pose3dEval, goal: &mut Vec<V>) {
    let bones = &row.given.bones;
    let over = (bones.first()).and_then(|b| *pose.parents.get(usize::from(b.0))?);
    let mut place = over.map_or(Affine3::IDENTITY, |p| pose.world_trs(p).0);
    for bone in bones {
        // A damaged rig may name a bone that is not there.
        if let Some(own) = pose.local.get(usize::from(bone.0)) {
            place = place.then(Affine3::from_trs(own.pos, own.rot, own.scale));
        }
        goal.push(fine(place.translation));
    }
    goal.push(fine(place.apply(row.given.tail)));
}

impl ClothRig3d {
    /// Lets the cloth follow `pose`, which has this tick's clips, inverse kinematics, springs and joint limits. `root` is where
    /// the character is drawn. Call it once a tick.
    pub fn step(
        &self,
        state: &mut ClothState3d,
        _root: Pose3d,
        pose: &mut Pose3dEval,
        _world: ClothWorld3d<'_>,
    ) {
        let count = self.nets.iter().map(Net::len).sum();
        let fresh = !state.started || state.points.len() != count;
        state.started = true;
        state.points.resize(count, Point::default());
        let mut points = state.points.as_mut_slice();
        let threads = &mut state.room.0;
        for (sheet, net) in self.sheets.iter().zip(&self.nets) {
            let (own, others) = points.split_at_mut(net.len());
            points = others;
            threads.goal.clear();
            for row in &sheet.rows {
                goals(row, pose, &mut threads.goal);
            }
            threads.at.clear();
            threads.speed.clear();
            if fresh {
                threads.at.extend_from_slice(&threads.goal);
                threads.speed.resize(net.len(), [0; 3]);
            } else {
                // A save may hold anything.
                let wide = |v: [i32; 3]| v.map(i64::from);
                let at = own.iter().map(|p| inside(wide(p.at)));
                threads.at.extend(at);
                let speed = own.iter().map(|p| net.slowed(wide(p.speed)));
                threads.speed.extend(speed);
            }
            let gravity = i64::from(sheet.feel.gravity.0);
            net.solve(threads, net.pushed([0, -gravity << 16, 0]));
            for (i, point) in own.iter_mut().enumerate() {
                *point = Point {
                    at: threads.at[i].map(|c| c as i32),
                    speed: threads.speed[i].map(|c| c as i32),
                };
            }
        }
    }
}
