//! How a cloth hangs now, and its tick (cloth contract, CLO-7, CLO-8, CLO-16 and CLO-22).

use crate::anim::Pose3dEval;
use crate::cloth::{ClothRig3d, Row, Stand};
use crate::cloth_contacts::{Body, Ends};
use crate::cloth_net::{Net, Threads, V, inside, sub};
use crate::collide::{Room, WorldCollider3d, at_rest};
use crate::data::Bone3dId;
use crate::q30;
use crate::wind::Wind3d;
use fixed::{Affine3, Fx, QuatFx, Vec3Fx, WorldPos3};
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

/// Where a collider of the world was, by its key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Last {
    key: u64,
    ends: Ends,
}

/// How the cloth of one character hangs now. It belongs in the game's state, one for each character.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClothState3d {
    started: bool,
    #[serde(with = "game::serde_pos3")]
    root_pos: WorldPos3,
    #[serde(with = "game::serde_quat")]
    root_rot: QuatFx,
    points: Vec<Point>,
    /// Where the ends of the rig's colliders were, and of those of the world that push some of it, by rising keys.
    own: Vec<Ends>,
    world: Vec<Last>,
    #[serde(skip)]
    room: Room<Threads>,
}

impl ClothState3d {
    pub fn new() -> Self {
        Self::default()
    }

    /// Lets the cloth start again where the animation has it in the next step, for a character that appears or changes
    /// completely.
    pub fn reset(&mut self) {
        self.started = false;
    }

    /// Tells that the character was put at `root` without moving there, so that nothing trails. The swing goes on, and
    /// no collider of the world is swept from where it was.
    pub fn teleport(&mut self, root: Pose3d) {
        self.world.clear();
        (self.root_pos, self.root_rot) = (root.pos, root.rot);
    }

    pub fn hash_into(&self, h: &mut StateHasher) {
        h.write_u32(u32::from(self.started));
        for i in 0..3 {
            h.write_i32(self.root_pos.chunk[i]);
            h.write_fx(self.root_pos.local[i]);
        }
        let turn = self.root_rot.components_q30();
        turn.into_iter().for_each(|c| h.write_i32(c));
        h.write_u32(self.points.len() as u32);
        for p in &self.points {
            p.at.into_iter().chain(p.speed).for_each(|c| h.write_i32(c));
        }
        h.write_u32(self.own.len() as u32);
        let own = self.own.iter().flatten().flatten();
        own.for_each(|c| h.write_i32(*c));
        h.write_u32(self.world.len() as u32);
        for last in &self.world {
            h.write_u32(last.key as u32);
            h.write_u32((last.key >> 32) as u32);
            last.ends.iter().flatten().for_each(|c| h.write_i32(*c));
        }
    }
}

/// The largest radius of a collider that counts.
const THICKEST: Fx = Fx::from_int(16);

fn whole(v: Vec3Fx) -> [i32; 3] {
    [v.x.0, v.y.0, v.z.0]
}

fn fine(v: Vec3Fx) -> V {
    [v.x, v.y, v.z].map(|c| i64::from(c.0) << 8)
}

/// How the character moved since the last tick, as a cloth with this `drag` feels it.
struct Moved {
    turn: Option<QuatFx>,
    shift: Vec3Fx,
}

impl Moved {
    /// Where the ends of a collider would be if it had stood still in the world, as far as the cloth feels that.
    fn carried(&self, ends: Ends) -> Ends {
        ends.map(|[x, y, z]| {
            let p = Vec3Fx::new(Fx(x), Fx(y), Fx(z));
            let p = self.turn.map_or(p, |turn| turn.rotate(p));
            whole(p.sub_sat(self.shift))
        })
    }

    /// `v`, of up to 64 units, turned.
    fn spun(&self, v: V) -> V {
        let Some(turn) = self.turn else {
            return v;
        };
        let [x, y, z] = v.map(|c| Fx(c as i32));
        let v = turn.rotate(Vec3Fx::new(x, y, z));
        [v.x, v.y, v.z].map(|c| i64::from(c.0))
    }
}

/// Where a bone is and how it is turned, in the space of the skeleton.
type Place = (Affine3, QuatFx);

/// Where `pose` has a bone that hangs on `above`.
fn below(above: Place, pose: &Pose3dEval, bone: Bone3dId) -> Option<Place> {
    let own = pose.local.get(usize::from(bone.0))?;
    let place = above.0.then(Affine3::from_trs(own.pos, own.rot, own.scale));
    Some((place, above.1.mul(own.rot)))
}

/// Where `pose` has a bone, which is worked out once a tick. The bones above it have to be as they stay for the tick.
fn find(bone: Bone3dId, pose: &Pose3dEval, placed: &mut [Option<Place>]) -> Place {
    let known = |placed: &[Option<Place>], b: Bone3dId| *placed.get(usize::from(b.0))?;
    if let Some(place) = known(placed, bone) {
        return place;
    }
    let over = pose.parents.get(usize::from(bone.0)).copied().flatten();
    let above = over.and_then(|over| known(placed, over));
    let place = above.and_then(|above| below(above, pose, bone));
    let place = place.unwrap_or_else(|| pose.world_trs(bone));
    if let Some(room) = placed.get_mut(usize::from(bone.0)) {
        *room = Some(place);
    }
    place
}

impl Row {
    /// What the row hangs on.
    fn above(&self, pose: &Pose3dEval, placed: &mut [Option<Place>]) -> Place {
        let first = self.given.bones.first();
        let over = first.and_then(|b| *pose.parents.get(usize::from(b.0))?);
        over.map_or((Affine3::IDENTITY, QuatFx::IDENTITY), |p| {
            find(p, pose, placed)
        })
    }

    /// Where `pose` has the start of the row and the end of each of its bones, seen from the character's origin.
    /// And which way is out there.
    fn goals(&self, mut place: Place, pose: &Pose3dEval, lift: Vec3Fx, t: &mut Threads) {
        t.out.push([0; 3]);
        for (&bone, &out) in self.given.bones.iter().zip(&self.outs) {
            // A damaged rig may name a bone that is not there.
            place = below(place, pose, bone).unwrap_or(place);
            t.goal.push(inside(fine(place.0.translation.add_sat(lift))));
            t.out.push(q30::rotate(place.1, out));
        }
        let end = place.0.apply(self.given.tail);
        t.goal.push(inside(fine(end.add_sat(lift))));
    }

    /// Turns each bone the shortest way that takes its end toward its point, from the top down.
    fn turn(
        &self,
        mut above: Place,
        pose: &mut Pose3dEval,
        lift: Vec3Fx,
        at: &[V],
        placed: &mut [Option<Place>],
    ) {
        for (k, &bone) in self.given.bones.iter().enumerate() {
            let Some(place) = below(above, pose, bone) else {
                continue;
            };
            let next = self.given.bones.get(k + 1);
            let next = next.and_then(|b| pose.local.get(usize::from(b.0)));
            let runs = q30::of(next.map_or(self.given.tail, |n| n.pos));
            let start = fine(place.0.translation.add_sat(lift));
            let toward = q30::unit(sub(at[k + 1], start));
            // A bone whose end is on its start, or whose point is there, stays as it is.
            if let (Some(runs), Some(toward)) = (runs, toward) {
                let turned = q30::turn_between(q30::rotate(place.1, runs), toward).mul(place.1);
                pose.local[usize::from(bone.0)].rot = above.1.conjugate().mul(turned);
            }
            // The place of the last one is only needed if something hangs on it.
            if k + 1 < self.given.bones.len() {
                above = below(above, pose, bone).unwrap_or(above);
                placed[usize::from(bone.0)] = Some(above);
            }
        }
    }
}

impl ClothRig3d {
    /// Lists the colliders of this tick, its own and then those of the world by their keys, and keeps their places for the next.
    /// None is swept if the state is `fresh`.
    fn place(
        &self,
        state: &mut ClothState3d,
        pose: &Pose3dEval,
        root: Pose3d,
        world: &[ClothCollider3d],
        fresh: bool,
    ) {
        let t = &mut state.room.0;
        t.bodies.clear();
        t.found.clear();
        t.placed.clear();
        t.placed.resize(pose.local.len(), None);
        t.solids.clear();
        t.made_for = None;
        // Room for all that were given, so that a later tick with no more of them needs none.
        let most = self.colliders.len() + world.len();
        t.bodies.reserve(most);
        t.solids.reserve(most);
        t.found.reserve(world.len());
        t.words = most.div_ceil(64);
        for (i, c) in self.colliders.iter().enumerate() {
            let there = usize::from(c.bone.0) < pose.local.len();
            let place = find(c.bone, pose, &mut t.placed).0;
            let ends = [c.from, c.to].map(|p| place.apply(p).add_sat(self.stand.lift));
            t.bodies.push(Body {
                ends: ends.map(whole),
                was: state.own.get(i).filter(|_| !fresh).copied(),
                radius: if there {
                    c.radius.min(THICKEST)
                } else {
                    Fx::ZERO
                },
                groups: c.groups,
            });
        }
        let groups = self.groups();
        let mine = world.iter().enumerate();
        let mine = mine.filter(|(_, c)| c.shape.groups & groups != 0);
        t.found.extend(mine.map(|(i, c)| (c.key, i)));
        t.found.sort_unstable();
        // Of two with the same key the first in the list counts.
        t.found.dedup_by_key(|f| f.0);
        // A save may have them in any order.
        let mut least = Some(0);
        state.world.retain(|last| {
            let rises = least.is_some_and(|least| last.key >= least);
            if rises {
                least = last.key.checked_add(1);
            }
            rises
        });
        let last = |key: u64| {
            let i = state.world.binary_search_by_key(&key, |l| l.key).ok()?;
            Some(state.world[i].ends).filter(|_| !fresh)
        };
        let upright = root.rot.conjugate();
        let into_rig = self.stand.into_rig;
        t.bodies.extend(t.found.iter().map(|&(key, i)| {
            let shape = &world[i].shape;
            let seen = |p| into_rig.apply_vector(upright.rotate(root.pos.delta_to(p)));
            let radius = at_rest(into_rig, shape.radius.max(Fx::ZERO));
            Body {
                ends: [shape.from, shape.to].map(|p| whole(seen(p))),
                was: last(key),
                radius: radius.min(THICKEST),
                groups: shape.groups,
            }
        }));
        let (own, others) = t.bodies.split_at(self.colliders.len());
        state.own.clear();
        state.own.extend(own.iter().map(|b| b.ends));
        state.world.clear();
        state.world.reserve(world.len());
        let keys = t.found.iter().map(|f| f.0);
        let ends = others.iter().map(|b| b.ends);
        let others = keys.zip(ends).map(|(key, ends)| Last { key, ends });
        state.world.extend(others);
    }

    /// Lets the cloth follow `pose`, which has this tick's clips, inverse kinematics, springs and joint limits, and turns its
    /// bones to where it hangs. `root` is where the character is drawn. Call it once a tick.
    pub fn step(
        &self,
        state: &mut ClothState3d,
        root: Pose3d,
        pose: &mut Pose3dEval,
        world: ClothWorld3d<'_>,
    ) {
        let count = self.nets.iter().map(Net::len).sum();
        let whole = state.points.len() == count && state.own.len() == self.colliders.len();
        let fresh = !state.started || !whole;
        if fresh {
            state.started = true;
            state.points.resize(count, Point::default());
            (state.root_pos, state.root_rot) = (root.pos, root.rot);
        }
        let Stand {
            into_rig,
            root_rot,
            lift,
        } = self.stand;
        let moved = (state.root_pos, state.root_rot) != (root.pos, root.rot);
        let upright = root.rot.conjugate();
        let seen = |v: Vec3Fx| into_rig.apply_vector(upright.rotate(v));
        let down = fine(seen(Vec3Fx::Y.neg()));
        let blows = fine(seen(world.wind.push));
        let shift = seen(state.root_pos.delta_to(root.pos));
        let turn = (state.root_rot != root.rot).then(|| {
            let turn = upright.mul(state.root_rot);
            root_rot.conjugate().mul(turn).mul(root_rot)
        });
        (state.root_pos, state.root_rot) = (root.pos, root.rot);
        self.place(state, pose, root, world.colliders, fresh);
        let mut points = state.points.as_mut_slice();
        let threads = &mut state.room.0;
        for (sheet, net) in self.sheets.iter().zip(&self.nets) {
            let (own, others) = points.split_at_mut(net.len());
            points = others;
            threads.above.clear();
            threads.goal.clear();
            threads.out.clear();
            threads.push.clear();
            let gravity = i64::from(sheet.feel.gravity.0);
            let fall = down.map(|c| (c >> 8) * gravity);
            for row in &sheet.rows {
                let place = row.above(pose, &mut threads.placed);
                row.goals(place, pose, lift, threads);
                threads.above.push(place);
                threads.push.push([0; 3]);
                // The end of a bone feels the gust that is on the bone.
                let feels = |&bone: &Bone3dId| {
                    let share = world.wind.share(bone, self.tick_rate);
                    let share = (i64::from(sheet.feel.wind.0) * i64::from(share.0)) >> 16;
                    net.pushed(std::array::from_fn(|i| fall[i] + (blows[i] >> 8) * share))
                };
                threads.push.extend(row.given.bones.iter().map(feels));
            }
            let drag = sheet.feel.drag;
            let carry = Moved {
                turn: turn.map(|t| QuatFx::IDENTITY.slerp(t, drag)),
                shift: shift.scale_sat(drag),
            };
            threads.at.clear();
            threads.speed.clear();
            if fresh {
                threads.at.extend_from_slice(&threads.goal);
                threads.speed.resize(net.len(), [0; 3]);
            } else {
                // A save may hold anything.
                let wide = |v: [i32; 3]| inside(v.map(i64::from));
                let at = own.iter().map(|p| carry.spun(wide(p.at)));
                threads
                    .at
                    .extend(at.map(|p| inside(sub(p, fine(carry.shift)))));
                let speed = own.iter().map(|p| carry.spun(wide(p.speed)));
                threads.speed.extend(speed.map(|v| net.slowed(v)));
            }
            net.meet(threads, drag, |ends| carry.carried(ends));
            net.solve(threads, moved);
            for (i, point) in own.iter_mut().enumerate() {
                *point = Point {
                    at: threads.at[i].map(|c| c as i32),
                    speed: threads.speed[i].map(|c| c as i32),
                };
            }
            let mut at = threads.at.as_slice();
            for (row, above) in sheet.rows.iter().zip(&threads.above) {
                let (own, others) = at.split_at(row.rest.len());
                row.turn(*above, pose, lift, own, &mut threads.placed);
                at = others;
            }
        }
    }
}
