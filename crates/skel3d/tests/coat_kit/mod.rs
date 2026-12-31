//! A knee-length coat, closed all round, over legs that walk, run and kick. It is the coat of the study before the file format.
#![allow(dead_code)]

use fixed::{Affine3, Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::Pose3d;
use skel3d::{
    Bone3dId, BoneData3d, ClothFeel3d, ClothRig3d, ClothRow3d, ClothSheet3d, ClothState3d,
    ClothWorld3d, Pose3dEval, SkeletonData3d, SpringCollider3d,
};

pub const ROWS: usize = 16;
pub const LINKS: usize = 4;
/// The hips, and a thigh and a shin on each side.
const BODY: usize = 5;
/// The first ticks of the walk, the run, the stop, the turn and the kick.
pub const WALK: i32 = 60;
pub const RUN: i32 = 240;
pub const STOP: i32 = 420;
pub const TURN: i32 = 540;
pub const KICK: i32 = 650;

fn part(num: i32, den: i32) -> Fx {
    Fx::ratio(num, den)
}

/// Thousandths of a unit.
fn vec(x: i32, y: i32, z: i32) -> Vec3Fx {
    Vec3Fx::new(part(x, 1000), part(y, 1000), part(z, 1000))
}

fn about(axis: Vec3Fx, degrees: Fx) -> QuatFx {
    QuatFx::from_axis_angle(axis, Angle::from_degrees_fx(degrees))
}

/// From 0 to 1 in `long` ticks after `from`, slowly at both ends.
fn soft(t: i32, from: i32, long: i32) -> Fx {
    let u = part((t - from).clamp(0, long), long);
    u * u * (Fx::from_int(3) - u * Fx::from_int(2))
}

/// Where point `k` of row `r` is at rest, seen from the ground.
fn hangs(r: usize, k: usize) -> Vec3Fx {
    let (sin, cos) = Angle((1 << 28) * r as u32).sin_cos();
    let down = part(k as i32, LINKS as i32);
    Vec3Fx::new(
        (part(1, 5) + part(9, 100) * down) * sin,
        part(51, 50) - part(27, 50) * down,
        (part(4, 25) + part(11, 100) * down) * cos,
    )
}

pub fn skeleton() -> SkeletonData3d {
    let mut bones = Vec::new();
    let mut add = |parent: Option<usize>, rest_pos: Vec3Fx| {
        bones.push(BoneData3d {
            name: String::new(),
            parent: parent.map(|p| Bone3dId(p as u16)),
            rest_pos,
            rest_rot: QuatFx::IDENTITY,
            rest_scale: Vec3Fx::ONE,
            inverse_bind: Affine3::IDENTITY,
        });
    };
    let hips = vec(0, 950, 0);
    add(None, hips);
    for (side, x) in [(0, 100), (1, -100)] {
        add(Some(0), vec(x, 0, 0));
        add(Some(1 + 2 * side), vec(0, -440, 0));
    }
    for r in 0..ROWS {
        add(Some(0), hangs(r, 0).sub(hips));
        for k in 1..LINKS {
            add(
                Some(BODY + r * LINKS + k - 1),
                hangs(r, k).sub(hangs(r, k - 1)),
            );
        }
    }
    SkeletonData3d::new(bones).unwrap()
}

pub fn first_bone(row: usize) -> Bone3dId {
    Bone3dId((BODY + row * LINKS) as u16)
}

pub fn sheet(feel: ClothFeel3d) -> ClothSheet3d {
    let row = |r: usize| {
        let (sin, cos) = Angle((1 << 28) * r as u32).sin_cos();
        let first = first_bone(r).0;
        ClothRow3d {
            bones: (first..first + LINKS as u16).map(Bone3dId).collect(),
            tail: hangs(r, LINKS).sub(hangs(r, LINKS - 1)),
            out: Vec3Fx::new(sin, Fx::ZERO, cos * part(5, 4)),
        }
    };
    ClothSheet3d {
        rows: (0..ROWS).map(row).collect(),
        closed: true,
        feel: ClothFeel3d { groups: 1, ..feel },
    }
}

pub fn legs() -> Vec<SpringCollider3d> {
    let limb = |bone: u16, long: i32, radius: i32| {
        SpringCollider3d::capsule(
            Bone3dId(bone),
            Vec3Fx::ZERO,
            vec(0, -long, 0),
            part(radius, 1000),
        )
    };
    vec![
        limb(1, 440, 85),
        limb(2, 430, 60),
        limb(3, 440, 85),
        limb(4, 430, 60),
    ]
}

/// The character with the coat on, from standing still on.
pub struct Coat {
    pub rig: SkeletonData3d,
    pub cloth: ClothRig3d,
    pub state: ClothState3d,
    /// As it was drawn last, and which tick that was.
    pub pose: Pose3dEval,
    pub tick: i32,
    /// How far a leg is raised in the kick, in degrees.
    pub kick: i32,
    gone: Fx,
    phase: Fx,
}

impl Coat {
    pub fn new(feel: ClothFeel3d, kick: i32) -> Self {
        let rig = skeleton();
        let cloth = ClothRig3d::new(&rig, 60, vec![sheet(feel)]).unwrap();
        Self {
            cloth: cloth.with_colliders(&rig, legs()).unwrap(),
            state: ClothState3d::new(),
            pose: rig.setup_pose_eval(),
            rig,
            tick: 0,
            kick,
            gone: Fx::ZERO,
            phase: Fx::ZERO,
        }
    }

    /// Goes on to the end of this tick.
    pub fn go_to(&mut self, tick: i32) {
        while self.tick < tick {
            self.step();
        }
    }

    pub fn step(&mut self) {
        self.tick += 1;
        let t = self.tick;
        let whole = Fx::from_int;
        let still = Fx::ONE - soft(t, STOP, 12);
        let run = soft(t, RUN, 30) * still;
        let walk = soft(t, WALK, 20) * still - run;
        self.gone -= (walk * part(7, 5) + run * whole(4)) / whole(60);
        self.phase += (walk * part(19, 20) + run * part(7, 5)) / whole(60);
        if self.phase > Fx::ONE {
            self.phase -= Fx::ONE;
        }
        let turn = |p: Fx| Angle::from_degrees_fx(p * whole(360));
        let mut pose = self.rig.setup_pose_eval();
        let hips = &mut pose.local[0];
        let bob = turn(self.phase + self.phase).cos() * (walk * part(1, 50) + run * part(9, 200));
        hips.pos.y = hips.pos.y + bob - run * part(1, 20);
        let sway = turn(self.phase).sin() * (walk * whole(5) + run * whole(8));
        let lean = about(Vec3Fx::X, Fx::ZERO - run * whole(8));
        hips.rot = lean.mul(about(Vec3Fx::Y, sway));
        for (side, thigh) in [(0, 1), (1, 3)] {
            let p = turn(self.phase + part(side, 2));
            let lift = (p.cos() + part(1, 4)).max(Fx::ZERO) * part(4, 5);
            let kick = if side == 0 {
                (soft(t, KICK, 8) - soft(t, KICK + 30, 12)) * whole(self.kick)
            } else {
                Fx::ZERO
            };
            let swing = p.sin() * (walk * whole(25) + run * whole(42));
            let hip = swing + walk * whole(4) + run * whole(20) + kick;
            let bent = walk * whole(50) + run * whole(85);
            let knee = walk * whole(6) + run * whole(18) + lift * bent;
            pose.local[thigh].rot = about(Vec3Fx::X, hip);
            pose.local[thigh + 1].rot = about(Vec3Fx::X, Fx::ZERO - knee);
        }
        let root = Pose3d {
            pos: WorldPos3::ORIGIN.offset(Vec3Fx::new(Fx::ZERO, Fx::ZERO, self.gone)),
            rot: about(Vec3Fx::Y, soft(t, TURN, 30) * whole(180)),
        };
        self.cloth
            .step(&mut self.state, root, &mut pose, ClothWorld3d::default());
        self.pose = pose;
    }

    /// Where a place in the space of a bone is.
    fn seen(&self, bone: Bone3dId, place: Vec3Fx) -> Vec3Fx {
        let turned = self.pose.world_rot(bone).rotate(place);
        self.pose.world_pos(bone).add(turned)
    }

    /// Where the row is pinned, and the ends of its bones.
    pub fn row(&self, r: usize) -> [Vec3Fx; LINKS + 1] {
        let bone = |k: usize| Bone3dId(first_bone(r).0 + k as u16);
        std::array::from_fn(|k| match k {
            LINKS => {
                let last = bone(LINKS - 1);
                let tail = hangs(r, LINKS).sub(hangs(r, LINKS - 1));
                self.seen(last, tail)
            }
            _ => self.pose.world_pos(bone(k)),
        })
    }

    /// How many rows have a point above where they are pinned.
    pub fn rows_up(&self) -> usize {
        let up = |r: &usize| {
            let row = self.row(*r);
            row[1..].iter().any(|p| p.y > row[0].y)
        };
        (0..ROWS).filter(up).count()
    }

    /// How many ends of bones are more than 2 thousandths deep in a leg.
    pub fn in_legs(&self) -> usize {
        let legs: Vec<_> = legs()
            .iter()
            .map(|c| {
                let [from, to] = [c.from, c.to].map(|p| self.seen(c.bone, p));
                (from, to, c.radius)
            })
            .collect();
        let inside = |p: &Vec3Fx| {
            legs.iter().any(|&(from, to, radius)| {
                let way = to.sub(from);
                let along = p.sub(from).dot(way) / way.dot(way);
                let near = from.add(way.scale(along.clamp(Fx::ZERO, Fx::ONE)));
                p.sub(near).length() < radius - part(1, 500)
            })
        };
        let rows = (0..ROWS).flat_map(|r| self.row(r)[1..].to_vec());
        rows.filter(inside).count()
    }
}
