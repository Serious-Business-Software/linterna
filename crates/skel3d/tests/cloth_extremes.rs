//! A cloth takes any number that it is given, needs no more room after its first tick, and has the same hash on every machine
//! (cloth contract, CLO-3 and CLO-25 to CLO-27).

mod cloth_kit;

use cloth_kit::{at, bone, curtain, places, ring, saved_points, still, turned, vec};
use fixed::{Angle, Fx, QuatFx, StateHash, Vec3Fx, WorldPos3};
use game::StateHasher;
use game::d3::Pose3d;
use skel3d::{
    Bone3dId, ClothCollider3d, ClothFeel3d, ClothRig3d, ClothRow3d, ClothSheet3d, ClothState3d,
    ClothWorld3d, Pose3dEval, SkeletonData3d, SpringCollider3d, Wind3d, WorldCollider3d,
};

const SPARE: Bone3dId = Bone3dId(1);

fn touchy() -> ClothFeel3d {
    ClothFeel3d {
        gravity: Fx::from_int(5),
        radius: Fx::ratio(1, 10),
        groups: 1,
        ..ClothFeel3d::cloak()
    }
}

/// Numbers from everywhere, the ends of their range among them.
struct Dice(u32);

impl Dice {
    fn roll(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        self.0 ^ self.0 >> 15
    }

    fn any(&mut self) -> i32 {
        let v = self.roll() as i32;
        match self.roll() % 8 {
            0 => i32::MAX,
            1 => i32::MIN,
            2 => 0,
            3 => v % 3,
            4 => v >> 14,
            _ => v,
        }
    }

    fn fx(&mut self) -> Fx {
        Fx(self.any())
    }

    fn vec(&mut self) -> Vec3Fx {
        Vec3Fx::new(self.fx(), self.fx(), self.fx())
    }

    fn turn(&mut self) -> QuatFx {
        QuatFx::from_axis_angle(self.vec(), Angle(self.roll()))
    }

    fn place(&mut self) -> WorldPos3 {
        let chunk = [self.any(), self.any(), self.any()];
        let near = WorldPos3 {
            chunk: [0; 3],
            ..WorldPos3::ORIGIN
        };
        let far = WorldPos3 {
            chunk,
            ..WorldPos3::ORIGIN
        };
        let from = if self.roll().is_multiple_of(4) {
            far
        } else {
            near
        };
        from.offset(self.vec())
    }

    fn feel(&mut self) -> ClothFeel3d {
        ClothFeel3d {
            hertz: [self.fx(), self.fx()],
            damping: self.fx(),
            gravity: self.fx(),
            drag: self.fx(),
            wind: self.fx(),
            radius: self.fx(),
            groups: self.roll() | 1,
            back: [self.fx(), self.fx()],
            bend: Angle(self.roll()),
            swing: Angle(self.roll()),
            fold: self.fx(),
            give: self.fx(),
            shear: self.fx(),
        }
    }

    fn collider(&mut self) -> ClothCollider3d {
        let shape = WorldCollider3d {
            from: self.place(),
            to: self.place(),
            radius: self.fx(),
            groups: self.roll() | 1,
        };
        ClothCollider3d {
            key: u64::from(self.roll() % 4),
            shape,
        }
    }
}

#[test]
fn it_takes_any_number_without_a_panic() {
    let mut dice = Dice(5);
    for i in 0..300 {
        let (rig, mut sheet) = if i % 2 == 0 {
            ring(4, 3, dice.feel())
        } else {
            curtain(3, 3, dice.feel())
        };
        sheet.rows[1].bones.truncate(2);
        sheet.rows[1].out = Vec3Fx::new(Fx(1), dice.fx(), dice.fx());
        let own = SpringCollider3d {
            bone: SPARE,
            from: dice.vec(),
            to: dice.vec(),
            radius: Fx(dice.any() & i32::MAX | 1),
            groups: 1,
        };
        let rate = [0, 1, 7, 60, 1_000, u32::MAX][i % 6];
        let cloth = ClothRig3d::new(&rig, rate, vec![sheet]).unwrap();
        let cloth = cloth.with_colliders(&rig, vec![own]).unwrap();
        let mut state = ClothState3d::new();
        for t in 0..12 {
            let mut pose = rig.setup_pose_eval();
            if t % 4 == 3 {
                // A pose that a broken clip made.
                for local in &mut pose.local {
                    (local.pos, local.rot, local.scale) = (dice.vec(), dice.turn(), dice.vec());
                }
            }
            let root = Pose3d {
                pos: dice.place(),
                rot: dice.turn(),
            };
            let colliders = [dice.collider(), dice.collider(), dice.collider()];
            let push = dice.vec();
            let wind = Wind3d::steady(push).gusting(dice.fx(), u64::from(dice.roll()) << 32);
            let world = ClothWorld3d {
                wind,
                colliders: &colliders,
            };
            cloth.step(&mut state, root, &mut pose, world);
            for p in places(&state) {
                assert!(p.iter().all(|c| c.abs() <= 32.0), "{p:?}");
            }
            if t % 5 == 4 {
                state.teleport(root);
            }
        }
    }
}

/// Every whole number in `value` that is not a count or a name of something is given a new one.
fn shuffle(value: &mut serde_json::Value, dice: &mut Dice) {
    match value {
        serde_json::Value::Array(all) => all.iter_mut().for_each(|v| shuffle(v, dice)),
        serde_json::Value::Object(all) => {
            for (name, v) in all {
                match name.as_str() {
                    "groups" | "bones" | "bone" | "tick_rate" | "bend" | "radius" => {}
                    "key" => *v = u64::from(dice.roll() % 5).into(),
                    _ => shuffle(v, dice),
                }
            }
        }
        serde_json::Value::Number(_) if dice.roll().is_multiple_of(3) => {
            *value = dice.any().into();
        }
        _ => {}
    }
}

#[test]
fn it_takes_any_save_without_a_panic() {
    let given = ring(5, 3, touchy());
    let own = SpringCollider3d::sphere(SPARE, vec(0, 40, 30), Fx::ratio(1, 5));
    let cloth = ClothRig3d::new(&given.0, 60, vec![given.1.clone()]).unwrap();
    let cloth = cloth.with_colliders(&given.0, vec![own]).unwrap();
    let mut dice = Dice(11);
    let mut state = ClothState3d::new();
    let bars = [3, 1, 2].map(|key| ClothCollider3d {
        key,
        shape: WorldCollider3d {
            from: WorldPos3::ORIGIN.offset(vec(-40, 30, 40 + key as i32 * 5)),
            to: WorldPos3::ORIGIN.offset(vec(40, 30, 45)),
            radius: Fx::ratio(1, 10),
            groups: 1,
        },
    });
    let world = ClothWorld3d {
        wind: Wind3d::steady(vec(0, 0, 300)),
        colliders: &bars,
    };
    for t in 0..10 {
        let root = at(vec(t, 0, 0), t);
        cloth.step(&mut state, root, &mut given.0.setup_pose_eval(), world);
    }
    let (state, cloth) = (
        serde_json::to_value(&state).unwrap(),
        serde_json::to_value(&cloth).unwrap(),
    );
    let mut loaded = 0;
    for _ in 0..1_000 {
        let (mut state, mut cloth) = (state.clone(), cloth.clone());
        shuffle(&mut state, &mut dice);
        if dice.roll().is_multiple_of(2) {
            shuffle(&mut cloth, &mut dice);
        }
        // Some numbers are refused when they are read, such as a rotation of no length.
        let (Ok(mut state), Ok(cloth)) = (
            serde_json::from_value::<ClothState3d>(state),
            serde_json::from_value::<ClothRig3d>(cloth),
        ) else {
            continue;
        };
        loaded += 1;
        for t in 0..6 {
            let root = at(vec(t, 0, 0), t);
            cloth.step(&mut state, root, &mut given.0.setup_pose_eval(), world);
        }
        let mut h = StateHasher::new();
        state.hash_into(&mut h);
        cloth.hash_into(&mut h);
    }
    assert!(loaded > 100, "{loaded}");
}

#[test]
fn a_rig_of_another_skeleton_gives_a_wrong_pose_and_no_panic() {
    let (large, sheet) = ring(6, 4, touchy());
    let cloth = ClothRig3d::new(&large, 60, vec![sheet]).unwrap();
    let last = Bone3dId(0);
    let cloth = cloth
        .with_colliders(
            &large,
            vec![SpringCollider3d::sphere(last, Vec3Fx::ZERO, Fx::ONE)],
        )
        .unwrap();
    for bones in [1, 2, 9] {
        let few: Vec<_> = large.bones()[..bones].to_vec();
        let small = SkeletonData3d::new(few).unwrap();
        let mut state = ClothState3d::new();
        for _ in 0..5 {
            let mut pose = small.setup_pose_eval();
            cloth.step(&mut state, still(), &mut pose, ClothWorld3d::default());
        }
    }
}

/// A closed skirt, two loose strips and one that hangs on the skirt, on a walk with wind, an arm and swords.
fn walk() -> (ClothRig3d, SkeletonData3d) {
    let (rig, skirt) = ring(9, 4, touchy());
    let mut bones = rig.bones().to_vec();
    let mut strip = |parent: Bone3dId, top: Vec3Fx, groups: u32| {
        let first = bones.len() as u16;
        bones.push(bone(Some(parent), top));
        for k in 0..2 {
            bones.push(bone(Some(Bone3dId(first + k)), vec(0, -20, 0)));
        }
        ClothSheet3d {
            rows: vec![ClothRow3d {
                bones: (0..3).map(|k| Bone3dId(first + k)).collect(),
                tail: vec(0, -20, 0),
                out: Vec3Fx::Z,
            }],
            closed: false,
            feel: ClothFeel3d {
                groups,
                hertz: [Fx::ratio(1, 2); 2],
                ..ClothFeel3d::cloak()
            },
        }
    };
    let sheets = vec![
        strip(cloth_kit::id(4, 3, 4), vec(0, -30, 0), 3),
        strip(SPARE, vec(-40, 110, 0), 0),
        strip(SPARE, vec(40, 110, 0), 2),
        skirt,
    ];
    let rig = SkeletonData3d::new(bones).unwrap();
    let cloth = ClothRig3d::new(&rig, 60, sheets).unwrap();
    let arm = SpringCollider3d::capsule(SPARE, vec(0, 90, 0), vec(10, 20, 10), Fx::ratio(1, 8));
    let ball = SpringCollider3d::sphere(Bone3dId(0), vec(5, 60, 0), Fx::ratio(3, 10));
    let own = vec![arm.in_groups(3), ball];
    (cloth.with_colliders(&rig, own).unwrap(), rig)
}

/// Tick `t` of it, with `most` swords.
fn tick(
    (cloth, rig): &(ClothRig3d, SkeletonData3d),
    state: &mut ClothState3d,
    t: i32,
    most: i32,
) -> Pose3dEval {
    let mut pose = rig.setup_pose_eval();
    pose.local[0].rot = turned(vec(1, 0, 1), (t % 30 - 15).abs());
    pose.local[1].rot = turned(vec(1, 2, 3), 5 * t);
    let root = at(vec(2 * t, 0, 3 * t.min(80)), (t - 60).clamp(0, 60) * 2);
    let swords: Vec<ClothCollider3d> = (0..most)
        .filter(|i| (t + i * 7) % 40 > 9)
        .map(|i| {
            let mid = root
                .pos
                .offset(turned(Vec3Fx::Y, 11 * t + 90 * i).rotate(vec(55, 40, 0)));
            let shape = WorldCollider3d {
                from: mid.offset(vec(0, -20, 10)),
                to: mid.offset(vec(10, 30, 0)),
                radius: Fx::ratio(1, 10),
                groups: 1 << (i % 3),
            };
            let key = u64::from(i as u32 * 77 % 10) << 33;
            ClothCollider3d { key, shape }
        })
        .collect();
    let world = ClothWorld3d {
        wind: Wind3d::steady(vec(300, 0, 200)).gusting(Fx::ratio(3, 5), t as u64),
        colliders: &swords,
    };
    cloth.step(state, root, &mut pose, world);
    pose
}

#[test]
fn it_needs_no_more_room_after_its_first_tick() {
    // What the debug text of a state says about its working room is how much of it there is.
    let room = |state: &ClothState3d| {
        let text = format!("{state:?}");
        let from = text.rfind("room: ").unwrap();
        text[from..].to_string()
    };
    let given = walk();
    let mut state = ClothState3d::new();
    let empty = room(&state);
    // The most colliders come first, though not all of them near the cloth. Later there are at most as many, elsewhere.
    tick(&given, &mut state, 10, 5);
    let first = room(&state);
    assert_ne!(first, empty);
    for t in 11..400 {
        tick(&given, &mut state, t, 5);
        assert_eq!(room(&state), first, "{t}");
    }
}

#[test]
fn a_run_has_the_hash_that_it_has_on_every_machine() {
    let given = walk();
    let mut state = ClothState3d::new();
    let mut h = StateHasher::new();
    given.0.hash_into(&mut h);
    let mut touched = false;
    for t in 0..240 {
        let pose = tick(&given, &mut state, t, 5);
        state.hash_into(&mut h);
        for local in &pose.local {
            local
                .rot
                .components_q30()
                .into_iter()
                .for_each(|c| h.write_i32(c));
        }
        let mut free = state.clone();
        if t == 120 {
            tick(&given, &mut free, t + 1, 0);
            let mut with = state.clone();
            tick(&given, &mut with, t + 1, 5);
            touched = saved_points(&with) != saved_points(&free);
        }
    }
    assert!(touched);
    let pinned = StateHash {
        a: 3_049_519_833,
        b: 515_368_365,
    };
    assert_eq!(h.finish(), pinned);
}
