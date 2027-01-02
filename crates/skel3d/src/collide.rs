//! Bodies that push spring bones out (joint limits and springs contract, JSP-37 to JSP-43, JSP-47).

use crate::anim::Pose3dEval;
use crate::data::{Bone3dId, Skel3dError, SkeletonData3d};
use crate::limits::check_bones;
use crate::q30::{self, Dir};
use crate::springs::SpringRig3d;
use fixed::{Affine3, Fx, Vec3Fx, WorldPos3, isqrt_u64, isqrt_u128};
use game::StateHasher;
use game::d3::Pose3d;
use serde::{Deserialize, Serialize};

/// A sphere or a capsule on a bone, which keeps springs out. It goes where the clips and inverse kinematics put
/// its bone. A spring that turns that bone, or one above it, does not take it along.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpringCollider3d {
    pub bone: Bone3dId,
    /// The middle of a sphere, or of one end of a capsule, in the bone's own space.
    #[serde(with = "game::serde_vec3")]
    pub from: Vec3Fx,
    /// The middle of the capsule's other end. The same as `from` for a sphere.
    #[serde(with = "game::serde_vec3")]
    pub to: Vec3Fx,
    /// Above 0, in the bone's own space, where the scales of the rest pose count and those of clips do not.
    #[serde(with = "game::serde_fx")]
    pub radius: Fx,
    /// A bit for each group that it is in. It pushes the springs that have one of them in [`SpringFeel3d::groups`].
    pub groups: u32,
}

impl SpringCollider3d {
    /// A sphere in the first group, bit 0.
    pub fn sphere(bone: Bone3dId, at: Vec3Fx, radius: Fx) -> Self {
        Self::capsule(bone, at, at, radius)
    }

    /// A capsule in the first group, bit 0.
    pub fn capsule(bone: Bone3dId, from: Vec3Fx, to: Vec3Fx, radius: Fx) -> Self {
        Self {
            bone,
            from,
            to,
            radius,
            groups: 1,
        }
    }

    pub fn in_groups(self, groups: u32) -> Self {
        Self { groups, ..self }
    }
}

/// A sphere or a capsule somewhere in the world in one tick, for [`SpringWorld3d::colliders`]: a weapon, a post, or the arm of
/// another character, for which there is [`SpringRig3d::colliders_in_world`].
///
/// [`SpringWorld3d::colliders`]: crate::SpringWorld3d::colliders
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorldCollider3d {
    /// The middles of the two ends. The same for a sphere.
    #[serde(with = "game::serde_pos3")]
    pub from: WorldPos3,
    #[serde(with = "game::serde_pos3")]
    pub to: WorldPos3,
    /// In the world. One of 0 or less pushes nothing.
    #[serde(with = "game::serde_fx")]
    pub radius: Fx,
    /// As in [`SpringCollider3d::groups`].
    pub groups: u32,
}

/// What a spring feels of the world around it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpringFeel3d {
    /// A bone that has a spring.
    pub bone: Bone3dId,
    /// How thick the bone is, all the way from its start to its end, 0 or more, in the bone's own space as [`SpringCollider3d::radius`] is.
    #[serde(with = "game::serde_fx")]
    pub radius: Fx,
    /// A bit for each group of colliders that pushes it. Those on the bone itself or below it never do.
    pub groups: u32,
    /// How much of the wind it feels, 0 to 10. A spring with 1 feels a wind as it would a gravity of the same strength.
    #[serde(with = "game::serde_fx")]
    pub wind: Fx,
}

impl SpringFeel3d {
    /// Nothing: no colliders, no thickness and no wind.
    pub fn new(bone: Bone3dId) -> Self {
        Self {
            bone,
            radius: Fx::ZERO,
            groups: 0,
            wind: Fx::ZERO,
        }
    }
}

/// `length` of the bone's own space in the skeleton's, at rest. Of three different scales the largest counts.
pub(crate) fn at_rest(place: Affine3, length: Fx) -> Fx {
    let along = |axis: Vec3Fx| place.apply_vector(axis.scale_sat(length)).length();
    [Vec3Fx::X, Vec3Fx::Y, Vec3Fx::Z]
        .map(along)
        .into_iter()
        .max()
        .unwrap_or(length)
}

pub(crate) fn hangs_on(rig: &SkeletonData3d, bone: Bone3dId, above: Bone3dId) -> bool {
    let up = |b: &Bone3dId| rig.bones()[usize::from(b.0)].parent;
    std::iter::successors(Some(bone), up).any(|b| b == above)
}

impl SpringRig3d {
    /// Sets what some of the springs feel. The others stay as they are.
    pub fn feeling(
        mut self,
        rig: &SkeletonData3d,
        feels: impl IntoIterator<Item = SpringFeel3d>,
    ) -> Result<Self, Skel3dError> {
        let mut feels: Vec<SpringFeel3d> = feels.into_iter().collect();
        feels.sort_by_key(|f| f.bone);
        check_bones(rig, feels.iter().map(|f| f.bone))?;
        let rest = rig.setup_pose_eval();
        for f in feels {
            let bone = f.bone;
            let bad = |problem| Skel3dError::BadJoint { bone, problem };
            if f.radius < Fx::ZERO {
                return Err(bad("has a spring with a radius below 0"));
            }
            let spring = self.springs.iter_mut().find(|s| s.bone == bone);
            let spring = spring.ok_or_else(|| bad("has no spring that could feel anything"))?;
            spring.radius = at_rest(rest.world_affine(bone), f.radius);
            spring.groups = f.groups;
            spring.wind = f.wind.clamp(Fx::ZERO, Fx::from_int(10));
        }
        self.meet(rig);
        Ok(self)
    }

    /// Puts these in the place of the colliders that it had. A bone can have several.
    pub fn with_colliders(
        mut self,
        rig: &SkeletonData3d,
        colliders: impl IntoIterator<Item = SpringCollider3d>,
    ) -> Result<Self, Skel3dError> {
        self.colliders = colliders.into_iter().collect();
        self.colliders.sort_by_key(|c| c.bone);
        let rest = rig.setup_pose_eval();
        for c in &mut self.colliders {
            let bone = c.bone;
            check_bones(rig, [bone])?;
            if c.radius <= Fx::ZERO {
                let problem = "has a collider with a radius that is not above 0";
                return Err(Skel3dError::BadJoint { bone, problem });
            }
            c.radius = at_rest(rest.world_affine(bone), c.radius).max(Fx(1));
        }
        self.meet(rig);
        Ok(self)
    }

    /// Lets `max_angle` and the joint limits of these springs give way to colliders, by as little as gets the bone out. For
    /// all others they have the last word. Joint limits only do so in [`Self::step_in`].
    pub fn with_soft_limits(
        mut self,
        bones: impl IntoIterator<Item = Bone3dId>,
    ) -> Result<Self, Skel3dError> {
        for bone in bones {
            let problem = "has no spring whose limits could give way";
            let spring = self.springs.iter_mut().find(|s| s.bone == bone);
            spring.ok_or(Skel3dError::BadJoint { bone, problem })?.soft = true;
        }
        Ok(self)
    }

    /// Lists for each spring the colliders that push it.
    fn meet(&mut self, rig: &SkeletonData3d) {
        self.touches.clear();
        for s in &mut self.springs {
            let from = self.touches.len() as u32;
            let mine = (0u32..)
                .zip(&self.colliders)
                .filter(|(_, c)| c.groups & s.groups != 0 && !hangs_on(rig, c.bone, s.bone));
            self.touches.extend(mine.map(|(i, _)| i));
            s.touches = [from, self.touches.len() as u32];
        }
    }

    /// Where the colliders of this character, drawn at `root`, are in the world when it has `pose`, to push the springs of
    /// others. Give it the pose after its own springs and limits, and they are where the bones are seen.
    pub fn colliders_in_world<'a>(
        &'a self,
        rig: &SkeletonData3d,
        root: Pose3d,
        pose: &'a Pose3dEval,
    ) -> impl Iterator<Item = WorldCollider3d> + use<'a> {
        let out = rig.root_transform();
        let there = |c: &&SpringCollider3d| usize::from(c.bone.0) < pose.local.len();
        // Sorted colliders can consume a single parent-first prefix of the finalized pose.
        // For sparse requests keep the allocation-free chain walk, also used for malformed saves.
        let count = pose.local.len();
        let mut dense = self.colliders.len().saturating_mul(8) >= count && self.colliders.len() > 1;
        let mut prefix = Vec::<Affine3>::new();
        self.colliders.iter().filter(there).map(move |c| {
            let index = usize::from(c.bone.0);
            if dense {
                if prefix.is_empty() {
                    prefix.reserve(count);
                }
                while prefix.len() <= index {
                    let i = prefix.len();
                    let parent = match pose.parents.get(i).copied().flatten() {
                        None => Affine3::IDENTITY,
                        Some(b) if usize::from(b.0) < i => prefix[usize::from(b.0)],
                        Some(_) => {
                            dense = false;
                            break;
                        }
                    };
                    let l = pose.local[i];
                    prefix.push(parent.then(Affine3::from_trs(l.pos, l.rot, l.scale)));
                }
            }
            let local = if dense {
                prefix[index]
            } else {
                pose.world_affine(c.bone)
            };
            let place = out.then(local);
            let world = |p: Vec3Fx| root.pos.offset(root.rot.rotate(place.apply(p)));
            WorldCollider3d {
                from: world(c.from),
                to: world(c.to),
                radius: at_rest(out, c.radius),
                groups: c.groups,
            }
        })
    }

    pub(crate) fn hash_colliders(colliders: &[SpringCollider3d], h: &mut StateHasher) {
        if !colliders.is_empty() {
            // No bone has this number.
            h.write_u32(u32::MAX - 2);
            h.write_u32(colliders.len() as u32);
        }
        for c in colliders {
            h.write_u32(u32::from(c.bone.0));
            for v in [c.from, c.to] {
                [v.x, v.y, v.z].into_iter().for_each(|c| h.write_fx(c));
            }
            h.write_fx(c.radius);
            h.write_u32(c.groups);
        }
    }

    /// Works out where the colliders are in `pose`, and after them those of the world, for a character at `root`. Says how many
    /// are its own.
    pub(crate) fn place(
        &self,
        pose: &Pose3dEval,
        root: Pose3d,
        others: &[WorldCollider3d],
        solids: &mut Vec<Solid>,
    ) -> usize {
        solids.clear();
        if !self.touches.is_empty() {
            self.place_own(pose, solids);
        }
        let own = solids.len();
        let upright = root.rot.conjugate();
        let into_rig = |p| {
            let way = upright.rotate(root.pos.delta_to(p));
            self.into_rig.apply_vector(way)
        };
        solids.extend(others.iter().map(|c| {
            let radius = at_rest(self.into_rig, c.radius.max(Fx::ZERO));
            Solid::new([c.from, c.to].map(into_rig), radius, c.groups)
        }));
        own
    }

    fn place_own(&self, pose: &Pose3dEval, solids: &mut Vec<Solid>) {
        let mut last: Option<(Bone3dId, Affine3)> = None;
        for c in &self.colliders {
            let there = usize::from(c.bone.0) < pose.local.len();
            let place = match last.filter(|l| l.0 == c.bone) {
                Some(l) => l.1,
                None => last.insert((c.bone, pose.world_affine(c.bone))).1,
            };
            let ends = [c.from, c.to].map(|p| place.apply(p).add_sat(self.lift));
            let radius = if there { c.radius } else { Fx::ZERO };
            solids.push(Solid::new(ends, radius, c.groups));
        }
    }
}

/// A collider where it is in this tick, in the skeleton's space.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Solid {
    from: Vec3Fx,
    /// To the other end, with 30 digits, and the square of that.
    way: [i64; 3],
    square: i128,
    /// The same as a direction, which a sphere has none of, and a length.
    axis: Dir,
    span: i64,
    radius: Fx,
    pub(crate) groups: u32,
    /// The middle of it all, and how far it goes from there, as an [`Fx`] is.
    heart: Vec3Fx,
    size: i64,
}

/// Room for what a tick works with, kept so that a step need not allocate. It says nothing about the state.
#[derive(Clone, Debug, Default)]
pub(crate) struct Room<T>(pub(crate) T);

impl<T> PartialEq for Room<T> {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl<T> Eq for Room<T> {}

/// A place or a way with 30 digits.
fn fine(v: Vec3Fx) -> [i64; 3] {
    [v.x, v.y, v.z].map(|c| i64::from(c.0) << 14)
}

fn dot(a: [i64; 3], b: [i64; 3]) -> i128 {
    (0..3).map(|i| i128::from(a[i]) * i128::from(b[i])).sum()
}

/// A stick from the start of a bone to its end, and how thick it is.
pub(crate) struct Stick {
    pub(crate) start: Vec3Fx,
    pub(crate) length: i64,
    pub(crate) radius: Fx,
}

/// How often the way to the side of a capsule is worked out again from where it led.
const STEPS: usize = 3;

pub(crate) fn long(v: [i64; 3]) -> i64 {
    isqrt_u128(dot(v, v) as u128) as i64
}

/// `a` and `b` mixed, with 30 digits, as a direction.
pub(crate) fn mix(a: Dir, times_a: i64, b: Dir, times_b: i64) -> Option<Dir> {
    q30::unit(std::array::from_fn(|i| {
        i64::from(a[i]) * times_a + i64::from(b[i]) * times_b
    }))
}

/// The cosine and sine, with 30 digits, of the angle between the sides `a` and `b` of a triangle whose third is `c`.
fn corner(a: i64, b: i64, c: i64) -> Option<[i64; 2]> {
    let [a, b, c] = [a, b, c].map(i128::from);
    let cos = ((a * a + b * b - c * c) << 30).checked_div(2 * a * b)?;
    let one = i128::from(q30::ONE);
    let cos = cos.clamp(-one, one) as i64;
    Some([
        cos,
        i64::from(isqrt_u64((q30::ONE * q30::ONE - cos * cos) as u64)),
    ])
}

/// The same for a stick of length `a` that starts `b` from a middle and may be no nearer to it than `c`, anywhere along it.
/// One that starts nearer goes no nearer still.
fn clear(a: i64, b: i64, c: i64) -> Option<[i64; 2]> {
    let [long, far, least] = [a, b, c].map(|v| i128::from(v) * i128::from(v));
    if far - least >= long {
        return corner(a, b, c);
    }
    let touch = isqrt_u128((far - least).max(0) as u128) as i128;
    let cos = ((touch << 30).checked_div(i128::from(b))? as i64).min(q30::ONE);
    let sin = isqrt_u64((q30::ONE * q30::ONE - cos * cos) as u64);
    Some([cos, i64::from(sin)])
}

/// Where the end of a stick is to a collider.
struct Near {
    /// From the start of the stick to the nearest point of the middle, and from there to the end of the stick.
    middle: [i64; 3],
    gap: [i64; 3],
    /// Whether that point lies between the ends of a capsule.
    beside: bool,
}

/// A stick that is in a collider and long enough to touch it with its side.
struct Across {
    /// From the start of the stick to the middle line of a capsule, square to it, or to the end that is in the way.
    middle: [i64; 3],
    /// How near the stick may be to it.
    reach: i64,
    /// Whether it is the side of a capsule.
    beside: bool,
}

impl Solid {
    fn new([from, to]: [Vec3Fx; 2], radius: Fx, groups: u32) -> Self {
        let way = fine(to.sub_sat(from));
        let square = dot(way, way);
        let axis = q30::unit(way).unwrap_or_default();
        let span = isqrt_u128(square as u128) as i64;
        let half = |a: Fx, b: Fx| Fx(((i64::from(a.0) + i64::from(b.0)) >> 1) as i32);
        Self {
            from,
            way,
            square,
            axis,
            span,
            radius,
            groups,
            heart: Vec3Fx::new(half(from.x, to.x), half(from.y, to.y), half(from.z, to.z)),
            size: (span >> 15) + i64::from(radius.0) + 4,
        }
    }

    /// Whether a stick cannot touch it, whatever way it points.
    fn far(&self, stick: &Stick) -> bool {
        let off = self.heart.sub_sat(stick.start);
        let square = |c: Fx| (i64::from(c.0) * i64::from(c.0)) as u64;
        let most = (self.size + stick.length + i64::from(stick.radius.0)).max(0);
        u128::from(square(off.x) + square(off.y) + square(off.z)) > (most as u128).pow(2)
    }

    /// What is in the way of a stick that points along `dir`, comes nearer than `reach`, and nearer than it starts, and is long
    /// enough to touch with its side.
    fn across(&self, stick: &Stick, dir: Dir, reach: i64) -> Option<Across> {
        let one = i128::from(q30::ONE);
        let from = fine(self.from.sub_sat(stick.start));
        let along = |v: [i64; 3], dir: Dir| (dot(v, dir.map(i64::from)) >> 30) as i64;
        let part =
            |dir: Dir, times: i64| dir.map(|c| ((i128::from(c) * i128::from(times)) >> 30) as i64);
        let length = stick.length << 14;
        // The start of the stick seen along the capsule, and the point of the stick that is nearest to a point of it.
        let (start, ahead) = (-along(from, self.axis), along(from, dir));
        let lean = if self.span > 0 {
            q30::dot(dir, self.axis)
        } else {
            0
        };
        let beside = |at: i64| ahead + ((i128::from(at) * i128::from(lean)) >> 30) as i64;
        let square = one * one - i128::from(lean).pow(2);
        let first = if square < 1 << 40 {
            // As good as side by side, where any point will do.
            length
        } else {
            let sum = i128::from(ahead) * one + i128::from(lean) * i128::from(start);
            ((sum << 30) / square).clamp(0, i128::from(length)) as i64
        };
        let on =
            (start + ((i128::from(first) * i128::from(lean)) >> 30) as i64).clamp(0, self.span);
        let at = beside(on).min(length);
        if at <= 0 {
            return None;
        }
        let to = |on: i64| -> [i64; 3] {
            let way = part(self.axis, on);
            std::array::from_fn(|i| from[i] + way[i])
        };
        let near = to(on);
        let point = part(dir, at);
        let gap = std::array::from_fn(|i| point[i] - near[i]);
        let gap = dot(gap, gap);
        if gap >= i128::from(reach).pow(2) {
            return None;
        }
        let top = start.clamp(0, self.span);
        let own = to(top);
        // A hair less than where it starts, so that rounding is not a touch.
        let reach = reach.min(long(own) - (reach >> 14));
        if reach <= 0 || gap >= i128::from(reach).pow(2) {
            return None;
        }
        let side = to(start);
        // Over the end of a capsule there is no side to pass.
        let over = top != start && dot(side, side) <= i128::from(reach).pow(2);
        let beside = on > 0 && on < self.span && !over;
        let middle = match beside {
            true => side,
            false if over => own,
            false => near,
        };
        if at == length {
            // One that is too short to touch with its side is brought out by its end.
            let share = if beside { square >> 30 } else { one };
            let long = (i128::from(length).pow(2) >> 30) * share;
            if long <= dot(middle, middle) - i128::from(reach).pow(2) {
                return None;
            }
        }
        Some(Across {
            middle,
            reach,
            beside,
        })
    }

    fn near(&self, stick: &Stick, dir: Dir) -> Near {
        let end = dir.map(|d| (i64::from(d) * stick.length) >> 16);
        let mut middle = fine(self.from.sub_sat(stick.start));
        let mut beside = false;
        if self.square > 0 {
            let along = dot(std::array::from_fn(|i| end[i] - middle[i]), self.way);
            beside = along > 0 && along < self.square;
            let share = (along.clamp(0, self.square) << 30) / self.square;
            for (m, way) in middle.iter_mut().zip(self.way) {
                *m += ((i128::from(way) * share) >> 30) as i64;
            }
        }
        let gap = std::array::from_fn(|i| end[i] - middle[i]);
        Near {
            middle,
            gap,
            beside,
        }
    }

    /// Whether a stick that points along `dir` is in this, by more than a part in `slack` of the way to the middle.
    pub(crate) fn holds(&self, stick: &Stick, dir: Dir, slack: i64) -> bool {
        let reach = (i64::from(self.radius.0) + i64::from(stick.radius.0)) << 14;
        let reach = reach - reach / slack;
        if self.radius <= Fx::ZERO || reach <= 0 || self.far(stick) {
            return false;
        }
        let gap = self.near(stick, dir).gap;
        dot(gap, gap) < i128::from(reach).pow(2) || self.across(stick, dir, reach).is_some()
    }

    /// Where a stick that points along `dir` into this has to point to lie on its surface, and which way leads further out.
    /// Nothing if all of it is outside, or at most a part in `slack` of the way to the middle inside.
    pub(crate) fn push(
        &self,
        stick: &Stick,
        dir: Dir,
        slack: Option<i64>,
    ) -> Option<(Dir, Option<Dir>)> {
        let reach = (i64::from(self.radius.0) + i64::from(stick.radius.0)) << 14;
        let reach = reach - slack.map_or(0, |part| reach / part);
        let nearly = reach - (reach >> 16);
        if self.radius <= Fx::ZERO || reach <= 0 || self.far(stick) {
            return None;
        }
        let outside = |near: &Near, least: i64| dot(near.gap, near.gap) >= i128::from(least).pow(2);
        let (mut to, mut near) = (dir, self.near(stick, dir));
        let mut across = self.across(stick, dir, reach);
        if across.is_none() && outside(&near, reach) {
            return None;
        }
        let mut side = None;
        for _ in 0..STEPS {
            let next = match across {
                Some(across) => across.step(self.axis, stick.length << 14, to),
                None => near
                    .step(stick.length << 14, reach, to)
                    .map(|to| (to, None)),
            };
            let Some(next) = next else {
                break;
            };
            (to, side) = next;
            near = self.near(stick, to);
            across = self.across(stick, to, nearly);
            if across.is_none() && outside(&near, nearly) {
                break;
            }
        }
        if near.beside && !outside(&near, nearly) {
            // The way out past the end of the stick is too long or there is none. This one is there, if not the shortest.
            to = self.round(stick, reach, dir)?;
            near = self.near(stick, to);
            side = None;
        }
        if side.is_some() {
            return Some((to, side));
        }
        let out = q30::unit(near.gap).and_then(|n| q30::unit(q30::beside(n, to)));
        Some((to, out))
    }

    /// Turns the stick about the way that the capsule runs, which keeps its end beside the same point of it.
    fn round(&self, stick: &Stick, reach: i64, dir: Dir) -> Option<Dir> {
        let axis = q30::unit(self.way)?;
        let flat = q30::beside(dir, axis);
        let across = long(flat).min(q30::ONE);
        let along = q30::dot(dir, axis);
        let middle = fine(self.from.sub_sat(stick.start));
        let part = dot(middle, axis.map(i64::from)) >> 30;
        let middle =
            std::array::from_fn(|i| middle[i] - ((i128::from(axis[i]) * part) >> 30) as i64);
        let away = long(middle);
        let toward = q30::unit(middle).unwrap_or_else(|| q30::square_to(axis));
        let width = (stick.length * across) >> 16;
        if width + away <= reach {
            // The stick starts inside and is too short this way, so it leans further out.
            let need = i128::from(reach - away) << 30;
            let lean = (need / i128::from(stick.length << 14)).min(i128::from(q30::ONE)) as i64;
            let rest = i64::from(isqrt_u64((q30::ONE * q30::ONE - lean * lean) as u64));
            return mix(toward, -lean, axis, if along < 0 { -rest } else { rest });
        }
        let [cos, sin] = if away > reach {
            clear(width, away, reach)?
        } else {
            corner(width, away, reach)?
        };
        let side = q30::unit(flat)
            .and_then(|f| q30::unit(q30::beside(f, toward)))
            .or_else(|| q30::unit(q30::cross(axis, toward)))?;
        let turned = mix(toward, cos, side, sin)?;
        mix(turned, across, axis, along)
    }
}

impl Across {
    /// Turns a stick of `length` that points along `dir` out of the middle, the shortest way, and says which way leads further
    /// out. `axis` is that of the capsule.
    fn step(&self, axis: Dir, length: i64, dir: Dir) -> Option<(Dir, Option<Dir>)> {
        let toward = q30::unit(self.middle)?;
        let [cos, sin] = clear(length, long(self.middle), self.reach)?;
        if !self.beside {
            let side = q30::unit(q30::beside(dir, toward));
            let side = side.unwrap_or_else(|| q30::square_to(toward));
            let to = mix(toward, cos, side, sin)?;
            return Some((to, mix(side, cos, toward, -sin)));
        }
        // Two planes through the start of the stick touch the capsule. It goes to the one on its side.
        let flat = q30::unit(q30::beside(dir, axis));
        let side = flat
            .and_then(|f| q30::unit(q30::beside(f, toward)))
            .or_else(|| q30::unit(q30::cross(axis, toward)))?;
        let out = mix(side, cos, toward, -sin)?;
        let deep = q30::dot(dir, out).min(0);
        let to = q30::unit(std::array::from_fn(|i| {
            i64::from(dir[i]) - ((i64::from(out[i]) * deep) >> 30)
        }))?;
        Some((to, Some(out)))
    }
}

impl Near {
    /// Turns a stick of `length` that points along `dir` the shortest way out: exactly from a ball, nearly from the side of a
    /// capsule. Nothing if the shortest way hardly leads out.
    fn step(&self, length: i64, reach: i64, dir: Dir) -> Option<Dir> {
        if !self.beside {
            // The stick, the way to the middle and the reach are a triangle.
            let toward = q30::unit(self.middle)?;
            let [cos, sin] = corner(length, long(self.middle), reach)?;
            let side = q30::unit(q30::beside(dir, toward));
            return mix(
                toward,
                cos,
                side.unwrap_or_else(|| q30::square_to(toward)),
                sin,
            );
        }
        let out = q30::beside(q30::unit(self.gap)?, dir);
        let slope = dot(out, out) >> 30;
        let deep = i128::from(reach - long(self.gap)) << 30;
        // In lengths of the stick, over the square of how much of the way out is across it.
        let turn = (deep << 30) / (i128::from(length) * slope.max(1));
        let turn = i64::try_from(turn).ok()?;
        if slope < 1 << 24 || turn > 4 * q30::ONE {
            return None;
        }
        q30::unit(std::array::from_fn(|i| {
            i64::from(dir[i]) + ((out[i] * turn) >> 30)
        }))
    }
}
