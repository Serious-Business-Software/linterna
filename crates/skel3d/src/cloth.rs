//! Rows of bones that are one sheet of cloth: what a cloth is made of, and its settings (cloth contract, CLO-1 to CLO-6 and CLO-36).

use crate::anim::Pose3dEval;
use crate::cloth_net::Net;
use crate::collide::{SpringCollider3d, at_rest, hangs_on};
use crate::data::{Bone3dId, Skel3dError, SkeletonData3d, affine3_serde};
use crate::limits::{angle_serde, check_bones};
use crate::q30::{self, Dir};
use crate::springs::SpringRig3d;
use fixed::{Affine3, Angle, Fx, QuatFx, Vec3Fx};
use game::StateHasher;
use serde::{Deserialize, Serialize};

/// The most points of all sheets together, sheets, and bones in a row.
const MOST_POINTS: usize = 1024;
const MOST_SHEETS: usize = 128;
pub(crate) const MOST_BONES: usize = 16;

/// Bones that hang one on the other. The start of the first goes where the pose has it, and the ends of all of them swing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClothRow3d {
    /// From the top down, each the child of the one before. A bone ends where the next one starts.
    pub bones: Vec<Bone3dId>,
    /// Where the last bone ends, in its own space.
    #[serde(with = "game::serde_vec3")]
    pub tail: Vec3Fx,
    /// Away from the body, in the axes of the first bone at rest.
    #[serde(with = "game::serde_vec3")]
    pub out: Vec3Fx,
}

/// Rows that are one piece of cloth. A sheet of one row is a ribbon.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClothSheet3d {
    /// Side by side, in order. They may have different lengths.
    pub rows: Vec<ClothRow3d>,
    /// Whether the last row is also beside the first, as in a skirt. Such a sheet has three rows or more.
    pub closed: bool,
    pub feel: ClothFeel3d,
}

/// How a sheet moves. Values outside the ranges given here are brought into them. Lengths are in the space of the skeleton.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClothFeel3d {
    /// How strongly it goes back to the animation, at the top and at the hem, 0 to 20.
    #[serde(with = "pair_serde")]
    pub hertz: [Fx; 2],
    /// How fast it loses speed, per second, 0 to 60.
    #[serde(with = "game::serde_fx")]
    pub damping: Fx,
    /// Pulls it down in the world, in units per second squared, up to 200.
    #[serde(with = "game::serde_fx")]
    pub gravity: Fx,
    /// How much of the movement of the whole character it feels, 0 to 1.
    #[serde(with = "game::serde_fx")]
    pub drag: Fx,
    /// How much of the wind it feels, 0 to 10.
    #[serde(with = "game::serde_fx")]
    pub wind: Fx,
    /// How thick it is to colliders, 0 to 4.
    #[serde(with = "game::serde_fx")]
    pub radius: Fx,
    /// A bit for each group of colliders that pushes it.
    pub groups: u32,
    /// How far behind the animation it gets, at the top and for each point further down, 0 to 32.
    #[serde(with = "pair_serde")]
    pub back: [Fx; 2],
    /// How much more a joint bends than it does at rest, up to half a turn.
    #[serde(with = "angle_serde")]
    pub bend: Angle,
    /// How far each bone swings from where the animation has it, up to half a turn, which is no bound. A collider can hold it
    /// further out. With 90 degrees a coat that is kicked up over the waist comes down again.
    #[serde(with = "angle_serde")]
    pub swing: Angle,
    /// Neighbours stay between these two times their distance at rest, 0 to 1 and 1 to 4.
    #[serde(with = "game::serde_fx")]
    pub fold: Fx,
    #[serde(with = "game::serde_fx")]
    pub give: Fx,
    /// The most that a diagonal gets, times its length at rest, 1 to 4.
    #[serde(with = "game::serde_fx")]
    pub shear: Fx,
}

impl ClothFeel3d {
    /// A cloak or a coat for a character of about 1.8 units. No collider pushes it until it has `groups`. `radius` and `back` are
    /// lengths, so a character of another size needs others. A cloth that floats round limbs which press it in wants a wider
    /// `back`.
    pub fn cloak() -> Self {
        Self {
            hertz: [Fx::ratio(9, 10), Fx::ratio(2, 5)],
            damping: Fx::ratio(5, 2),
            gravity: Fx::ratio(49, 5),
            drag: Fx::ratio(4, 5),
            wind: Fx::ONE,
            radius: Fx::ratio(1, 50),
            groups: 0,
            back: [Fx::ratio(1, 25), Fx::ratio(1, 20)],
            bend: Angle::from_degrees(25),
            swing: Angle::from_degrees(90),
            fold: Fx::ratio(1, 2),
            give: Fx::ratio(21, 20),
            shear: Fx::ratio(11, 10),
        }
    }

    /// A loose strip, which is a sheet of one row, on such a character. It hangs down sooner than a cloak and feels less of how
    /// the character moves.
    pub fn strip() -> Self {
        Self {
            hertz: [Fx::from_int(2); 2],
            drag: Fx::ratio(2, 5),
            gravity: Fx::from_int(10),
            ..Self::cloak()
        }
    }

    fn in_range(self) -> Self {
        let to = |v: Fx, most: i32| v.clamp(Fx::ZERO, Fx::from_int(most));
        let times = |v: Fx| v.clamp(Fx::ONE, Fx::from_int(4));
        let heavy = Fx::from_int(200);
        Self {
            hertz: self.hertz.map(|v| to(v, 20)),
            damping: to(self.damping, 60),
            gravity: self.gravity.clamp(-heavy, heavy),
            drag: to(self.drag, 1),
            wind: to(self.wind, 10),
            radius: to(self.radius, 4),
            groups: self.groups,
            back: self.back.map(|v| to(v, 32)),
            bend: self.bend.min(Angle::HALF_TURN),
            swing: self.swing.min(Angle::HALF_TURN),
            fold: to(self.fold, 1),
            give: times(self.give),
            shear: times(self.shear),
        }
    }

    fn hash_into(&self, h: &mut StateHasher) {
        let one = [
            self.damping,
            self.gravity,
            self.drag,
            self.wind,
            self.radius,
        ];
        let next = [self.fold, self.give, self.shear];
        let all = self.hertz.iter().chain(&self.back).chain(&one).chain(&next);
        all.for_each(|v| h.write_fx(*v));
        h.write_u32(self.groups);
        h.write_u32(self.bend.0);
        h.write_u32(self.swing.0);
    }
}

mod pair_serde {
    use fixed::Fx;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(v: &[Fx; 2], s: S) -> Result<S::Ok, S::Error> {
        v.map(|v| v.0).serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[Fx; 2], D::Error> {
        Ok(<[i32; 2]>::deserialize(d)?.map(Fx))
    }
}

/// A row and what the skeleton says about it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Row {
    pub given: ClothRow3d,
    /// Where its points are at rest: the start of the first bone and the end of each.
    pub rest: Vec<[i32; 3]>,
    /// Away from the body in the axes of each bone.
    pub outs: Vec<Dir>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Sheet {
    pub rows: Vec<Row>,
    pub closed: bool,
    pub feel: ClothFeel3d,
}

/// The cloth of one skeleton, worked out for one tick rate. Keep it beside the [`SkeletonData3d`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "Saved")]
pub struct ClothRig3d {
    /// Every sheet after those that it hangs on.
    pub(crate) sheets: Vec<Sheet>,
    pub(crate) tick_rate: u32,
    pub(crate) stand: Stand,
    /// Those that push some of it.
    pub(crate) colliders: Vec<SpringCollider3d>,
    /// One for each sheet, made from it.
    #[serde(skip)]
    pub(crate) nets: Vec<Net>,
}

/// What of a rig is saved.
#[derive(Deserialize)]
struct Saved {
    sheets: Vec<Sheet>,
    tick_rate: u32,
    stand: Stand,
    colliders: Vec<SpringCollider3d>,
}

impl From<Saved> for ClothRig3d {
    /// Brings the settings into their ranges and works out the rest. A save may hold anything.
    fn from(saved: Saved) -> Self {
        let mut sheets = saved.sheets;
        let tick_rate = saved.tick_rate.clamp(1, 1000);
        for sheet in &mut sheets {
            sheet.feel = sheet.feel.in_range();
            for row in &mut sheet.rows {
                let bones = row.given.bones.len();
                row.rest.resize(bones + 1, [0; 3]);
                row.outs.resize(bones, [0; 3]);
                let one = q30::ONE as i32;
                for out in &mut row.outs {
                    *out = out.map(|c| c.clamp(-one, one));
                }
            }
        }
        Self {
            nets: sheets.iter().map(|s| Net::new(s, tick_rate)).collect(),
            sheets,
            tick_rate,
            stand: saved.stand,
            colliders: saved.colliders,
        }
    }
}

/// How the skeleton stands in the character's space.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Stand {
    /// Takes a direction of the character's space to the skeleton's, whose root may be turned and scaled.
    #[serde(with = "affine3_serde")]
    pub into_rig: Affine3,
    #[serde(with = "game::serde_quat")]
    pub root_rot: QuatFx,
    /// Where the character's origin is, seen from the skeleton's.
    #[serde(with = "game::serde_vec3")]
    pub lift: Vec3Fx,
}

impl Stand {
    fn new(rig: &SkeletonData3d) -> Self {
        let root = rig.root_transform();
        let into_rig = root.inverse().unwrap_or(Affine3::IDENTITY);
        Self {
            into_rig,
            root_rot: QuatFx::look_rotation(root.cols[2].neg(), root.cols[1]),
            lift: into_rig.apply_vector(root.translation),
        }
    }
}

pub(crate) fn bad<T>(bone: Bone3dId, problem: &'static str) -> Result<T, Skel3dError> {
    Err(Skel3dError::BadJoint { bone, problem })
}

impl ClothRig3d {
    /// `tick_rate` is that of the game, up to 1000.
    pub fn new(
        rig: &SkeletonData3d,
        tick_rate: u32,
        sheets: Vec<ClothSheet3d>,
    ) -> Result<Self, Skel3dError> {
        // Errors name a bone. One that is about a sheet or a row without any names the first.
        let any = Bone3dId(0);
        if sheets.len() > MOST_SHEETS {
            return bad(any, "is in a skeleton with more than 128 sheets of cloth");
        }
        let mut owner = vec![None; rig.bones().len()];
        let mut points = 0;
        for (i, sheet) in sheets.iter().enumerate() {
            if sheet.rows.is_empty() {
                return bad(any, "stands for a sheet of cloth that has no rows");
            }
            for row in &sheet.rows {
                let Some(&first) = row.bones.first() else {
                    return bad(any, "stands for a row of cloth that has no bones");
                };
                if sheet.closed && sheet.rows.len() < 3 {
                    return bad(first, "is in a closed sheet with fewer than three rows");
                }
                points += row.bones.len() + 1;
                if row.bones.len() > MOST_BONES || points > MOST_POINTS {
                    return bad(first, "starts a row past the 16 bones or 1024 points");
                }
                let mut over = None;
                for &bone in &row.bones {
                    let Some(data) = rig.bones().get(usize::from(bone.0)) else {
                        return bad(bone, "is not in the skeleton");
                    };
                    if owner[usize::from(bone.0)].replace(i).is_some() {
                        return bad(bone, "is in a cloth twice");
                    }
                    if over.is_some() && data.parent != over {
                        return bad(bone, "is not the child of the bone before it in its row");
                    }
                    over = Some(bone);
                }
            }
        }
        let order = in_order(rig, &sheets, &owner)?;
        let rest = rig.setup_pose_eval();
        let made = order.into_iter().map(|i| {
            let rows = sheets[i].rows.iter().map(|row| Row::new(&rest, row));
            Ok(Sheet {
                rows: rows.collect::<Result<_, Skel3dError>>()?,
                closed: sheets[i].closed,
                feel: sheets[i].feel,
            })
        });
        let sheets = made.collect::<Result<_, Skel3dError>>()?;
        let stand = Stand::new(rig);
        Ok(Saved {
            sheets,
            tick_rate,
            stand,
            colliders: Vec::new(),
        }
        .into())
    }

    /// Puts these in the place of the colliders that it had. They are pushed out of the cloth in this order. One whose groups no
    /// sheet has is left out, and one on a bone of a row or below it is refused: the cloth moves that bone.
    pub fn with_colliders(
        mut self,
        rig: &SkeletonData3d,
        colliders: Vec<SpringCollider3d>,
    ) -> Result<Self, Skel3dError> {
        let rest = rig.setup_pose_eval();
        let groups = self.groups();
        self.colliders.clear();
        for c in colliders {
            check_bones(rig, [c.bone])?;
            if c.radius <= Fx::ZERO {
                return bad(c.bone, "has a collider with a radius that is not above 0");
            }
            let carries = |r: &Row| hangs_on(rig, c.bone, r.given.bones[0]);
            if self.rows().any(carries) {
                return bad(
                    c.bone,
                    "has a collider and is moved by the cloth it would push",
                );
            }
            if c.groups & groups != 0 {
                let radius = at_rest(rest.world_affine(c.bone), c.radius).max(Fx(1));
                self.colliders.push(SpringCollider3d { radius, ..c });
            }
        }
        Ok(self)
    }

    /// The pins that are inside a collider at rest, each as the first bone of its row and the bone of the collider. The thickness
    /// of the sheet counts, and only colliders that push it do. A cloth hangs badly from such a pin, so it is mostly a mistake,
    /// but a strip that starts in a sleeve may want it. `rig` is the skeleton that this was made for.
    pub fn pins_in_colliders(&self, rig: &SkeletonData3d) -> Vec<(Bone3dId, Bone3dId)> {
        let pose = rig.setup_pose_eval();
        let mut found = Vec::new();
        for sheet in &self.sheets {
            for row in &sheet.rows {
                let (Some(&first), Some(&pin)) = (row.given.bones.first(), row.rest.first()) else {
                    continue;
                };
                let holds = |c: &&SpringCollider3d| {
                    let there = usize::from(c.bone.0) < pose.local.len();
                    there && c.groups & sheet.feel.groups != 0 && {
                        let place = pose.world_affine(c.bone);
                        let ends = [c.from, c.to].map(|p| place.apply(p));
                        let reach = i128::from(c.radius.0) + i128::from(sheet.feel.radius.0);
                        off_line(pin, ends) < reach * reach
                    }
                };
                let inside = self.colliders.iter().filter(holds);
                found.extend(inside.map(|c| (first, c.bone)));
            }
        }
        found
    }

    /// All groups that push some sheet.
    pub(crate) fn groups(&self) -> u32 {
        self.sheets.iter().fold(0, |all, s| all | s.feel.groups)
    }

    pub(crate) fn rows(&self) -> impl Iterator<Item = &Row> {
        self.sheets.iter().flat_map(|s| &s.rows)
    }

    /// Refuses a bone that is in a row and has a spring too: both would turn it, and the cloth would have the last word.
    pub fn refuse_springs(&self, springs: &SpringRig3d) -> Result<(), Skel3dError> {
        let mut bones = self.rows().flat_map(|r| &r.given.bones);
        let both = bones.find(|b| springs.springs.iter().any(|s| s.bone == **b));
        both.map_or(Ok(()), |&b| bad(b, "is in a cloth and has a spring too"))
    }

    /// What only depends on the skeleton is left to the hash of that.
    pub fn hash_into(&self, h: &mut StateHasher) {
        h.write_u32(self.tick_rate);
        h.write_u32(self.sheets.len() as u32);
        for sheet in &self.sheets {
            sheet.feel.hash_into(h);
            h.write_u32(u32::from(sheet.closed));
            h.write_u32(sheet.rows.len() as u32);
            for ClothRow3d { bones, tail, out } in sheet.rows.iter().map(|r| &r.given) {
                h.write_u32(bones.len() as u32);
                bones.iter().for_each(|b| h.write_u32(b.0.into()));
                let ways = [tail.x, tail.y, tail.z, out.x, out.y, out.z];
                ways.into_iter().for_each(|v| h.write_fx(v));
            }
        }
        SpringRig3d::hash_colliders(&self.colliders, h);
    }
}

/// The square of how far a place is from the line between two others, with 32 digits.
fn off_line(place: [i32; 3], ends: [Vec3Fx; 2]) -> i128 {
    let [start, end] = ends.map(|p| [p.x.0, p.y.0, p.z.0].map(i64::from));
    let way: [i64; 3] = std::array::from_fn(|i| end[i] - start[i]);
    let dir = q30::unit(way).unwrap_or_default().map(i128::from);
    let from: [i64; 3] = std::array::from_fn(|i| i64::from(place[i]) - start[i]);
    let along = |v: [i64; 3]| (0..3).map(|i| i128::from(v[i]) * dir[i]).sum::<i128>() >> 30;
    let far = along(from).clamp(0, along(way).max(0));
    let gap = |i: usize| i128::from(from[i]) - ((dir[i] * far) >> 30);
    (0..3).map(|i| gap(i) * gap(i)).sum()
}

impl Row {
    fn new(pose: &Pose3dEval, given: &ClothRow3d) -> Result<Self, Skel3dError> {
        let bones = &given.bones;
        let mut rest: Vec<Vec3Fx> = bones.iter().map(|&b| pose.world_pos(b)).collect();
        rest.push(pose.world_trs(bones[bones.len() - 1]).0.apply(given.tail));
        if let Some(k) = (0..bones.len()).find(|&k| rest[k] == rest[k + 1]) {
            return bad(bones[k], "has no length, so it cannot be in a cloth");
        }
        let Some(out) = q30::of(given.out) else {
            return bad(bones[0], "starts a row of cloth whose `out` has no length");
        };
        let out = q30::rotate(pose.world_rot(bones[0]), out);
        let of = |&b: &Bone3dId| q30::rotate(pose.world_rot(b).conjugate(), out);
        Ok(Self {
            given: given.clone(),
            rest: rest.iter().map(|p| [p.x.0, p.y.0, p.z.0]).collect(),
            outs: bones.iter().map(of).collect(),
        })
    }
}

/// Puts each sheet after those that its rows hang on, and else leaves them as they are. `owner` has the sheet of each bone.
fn in_order(
    rig: &SkeletonData3d,
    sheets: &[ClothSheet3d],
    owner: &[Option<usize>],
) -> Result<Vec<usize>, Skel3dError> {
    let up = |b: &Bone3dId| rig.bones()[usize::from(b.0)].parent;
    // The sheets above each, with the bone that hangs there.
    let mut above = vec![Vec::new(); sheets.len()];
    for (i, sheet) in sheets.iter().enumerate() {
        for first in sheet.rows.iter().map(|r| r.bones[0]) {
            for bone in std::iter::successors(up(&first), up) {
                match owner[usize::from(bone.0)] {
                    Some(own) if own == i => return bad(first, "hangs on its own sheet of cloth"),
                    Some(other) => above[i].push(other),
                    None => {}
                }
            }
        }
    }
    let mut order = Vec::with_capacity(sheets.len());
    while order.len() < sheets.len() {
        let ready = |i: &usize| !order.contains(i) && above[*i].iter().all(|a| order.contains(a));
        let Some(next) = (0..sheets.len()).find(ready) else {
            let left = (0..sheets.len()).find(|i| !order.contains(i));
            let bone = left.map_or(Bone3dId(0), |i| sheets[i].rows[0].bones[0]);
            return bad(
                bone,
                "is in a sheet of cloth that hangs on itself through others",
            );
        };
        order.push(next);
    }
    Ok(order)
}
