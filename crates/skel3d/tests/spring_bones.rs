//! Springs lag behind the animation, swing past it and come to rest where it is.

use fixed::{Affine3, Angle, Fx, QuatFx, Vec3Fx, WorldPos3};
use game::d3::Pose3d;
use skel3d::{
    Bone3dId, BoneData3d, JointLimit3d, JointLimits3d, Pose3dEval, Skeleton3d, SkeletonData3d,
    SpringBone3d, SpringRig3d, SpringState3d,
};

const DOWN: Vec3Fx = Vec3Fx::new(Fx::ZERO, Fx(-65_536), Fx::ZERO);

fn turn(axis: Vec3Fx, degrees: i32) -> QuatFx {
    QuatFx::from_axis_angle(axis, Angle::from_degrees(degrees))
}

fn along_x(v: Fx) -> Vec3Fx {
    Vec3Fx::new(v, Fx::ZERO, Fx::ZERO)
}

/// Bones along x, each half a unit long.
fn row(bones: usize) -> SkeletonData3d {
    let bone = |i: usize| BoneData3d {
        name: format!("b{i}"),
        parent: i.checked_sub(1).map(|p| Bone3dId(p as u16)),
        rest_pos: along_x(Fx::ratio(1, 2)),
        rest_rot: QuatFx::IDENTITY,
        rest_scale: Vec3Fx::ONE,
        inverse_bind: Affine3::IDENTITY,
    };
    SkeletonData3d::new((0..bones).map(bone).collect()).unwrap()
}

fn spring(bone: u16) -> SpringBone3d {
    SpringBone3d {
        hertz: Fx::from_int(2),
        damping: Fx::ratio(3, 10),
        max_angle: Angle::from_degrees(170),
        drag: Fx::ONE,
        ..SpringBone3d::new(Bone3dId(bone))
    }
}

fn at(pos: Vec3Fx, rot: QuatFx) -> Pose3d {
    Pose3d {
        pos: WorldPos3::ORIGIN.offset(pos),
        rot,
    }
}

fn still() -> Pose3d {
    at(Vec3Fx::ZERO, QuatFx::IDENTITY)
}

/// The angle of a bone in the plane of x and y, in degrees.
fn rise(pose: &Pose3dEval, bone: u16) -> Fx {
    let d = pose.world_rot(Bone3dId(bone)).rotate(Vec3Fx::X);
    Angle::atan2(d.y, d.x).to_degrees_fx()
}

fn assert_near(a: Fx, b: Fx, within: Fx, what: &str) {
    assert!((a - b).abs() <= within, "{what}: {a:?}, not {b:?}");
}

/// Swings the last bone of two for 240 ticks after the clip has turned it by 40 degrees at once.
fn after_a_turn(spring: SpringBone3d) -> (Vec<Fx>, bool) {
    let rig = row(2);
    let springs = SpringRig3d::new(&rig, 60, [spring]).unwrap();
    let mut state = SpringState3d::new();
    springs.step(&mut state, still(), &mut rig.setup_pose_eval());
    let mut clip = rig.setup_pose_eval();
    clip.local[1].rot = turn(Vec3Fx::Z, 40);
    let mut rises = Vec::new();
    let mut last = clip.clone();
    for _ in 0..240 {
        last = clip.clone();
        springs.step(&mut state, still(), &mut last);
        rises.push(rise(&last, 1));
    }
    (rises, last == clip)
}

#[test]
fn a_spring_starts_late_swings_past_and_settles_on_the_clip() {
    let (rises, settled) = after_a_turn(spring(1));
    assert!(rises[0] < Fx::from_int(2), "{:?}", rises[0]);
    let (peak_at, peak) = rises.iter().enumerate().max_by_key(|r| *r.1).unwrap();
    // A swing with this damping passes by 37 %, after half of a turn that takes 1 / (2 hertz * 0.954) seconds.
    assert_near(*peak, Fx::ratio(549, 10), Fx::from_int(1), "peak");
    assert!((14..=17).contains(&peak_at), "{peak_at}");
    let low = *rises[peak_at..].iter().min().unwrap();
    assert_near(low, Fx::ratio(345, 10), Fx::from_int(1), "way back");
    assert!(settled, "it never came to rest: {:?}", rises[239]);
}

#[test]
fn a_damped_spring_comes_late_but_does_not_pass() {
    let slow = SpringBone3d {
        damping: Fx::ONE,
        ..spring(1)
    };
    let (rises, settled) = after_a_turn(slow);
    assert!(rises[5] < Fx::from_int(15), "{:?}", rises[5]);
    assert!(rises.iter().all(|r| *r < Fx::ratio(401, 10)));
    assert!(rises.windows(2).all(|w| w[1] >= w[0] - Fx(64)));
    assert!(settled);
}

#[test]
fn each_bone_of_a_chain_comes_later_than_the_one_above() {
    let rig = row(5);
    let run = |order: [u16; 4]| {
        let springs = SpringRig3d::new(&rig, 60, order.map(spring)).unwrap();
        let (mut state, mut poses) = (SpringState3d::new(), Vec::new());
        for tick in 0..400 {
            let mut pose = rig.setup_pose_eval();
            if tick > 0 {
                pose.local[0].rot = turn(Vec3Fx::Z, 50);
            }
            springs.step(&mut state, still(), &mut pose);
            poses.push(pose);
        }
        poses
    };
    let poses = run([1, 2, 3, 4]);
    let half_way = |bone: u16| {
        let there = |p: &Pose3dEval| rise(p, bone) > Fx::from_int(25);
        poses.iter().position(there).unwrap()
    };
    let when = [1, 2, 3, 4].map(half_way);
    assert!(when.windows(2).all(|w| w[0] < w[1]), "{when:?}");
    let last = poses.last().unwrap();
    for bone in 1..5 {
        assert_near(rise(last, bone), Fx::from_int(50), Fx::ratio(1, 50), "end");
        assert_eq!(last.local[usize::from(bone)].pos, rig.bones()[1].rest_pos);
    }
    assert_eq!(run([3, 1, 4, 2]), poses);
}

#[test]
fn gravity_pulls_down_in_the_world_however_the_character_is_turned() {
    // Balance is where the pull, 9.8, meets the spring, (2 pi * 2) squared times half a unit: 7.07 degrees.
    let heavy = SpringBone3d {
        gravity: Fx::ratio(98, 10),
        ..spring(1)
    };
    let sag = Fx::ratio(707, 100);
    let spin = turn(Vec3Fx::Z, 180);
    for (root, model, wanted) in [
        (QuatFx::IDENTITY, QuatFx::IDENTITY, -sag),
        (turn(Vec3Fx::Y, 90), QuatFx::IDENTITY, -sag),
        (spin, QuatFx::IDENTITY, -sag),
        (QuatFx::IDENTITY, spin, -sag),
        (turn(Vec3Fx::X, 180), turn(Vec3Fx::Y, 180), -sag),
        (turn(Vec3Fx::Z, 90), QuatFx::IDENTITY, Fx::ZERO),
    ] {
        let turned = Affine3::from_trs(Vec3Fx::Y, model, Vec3Fx::ONE);
        let rig = row(2).with_root_transform(turned);
        let springs = SpringRig3d::new(&rig, 60, [heavy]).unwrap();
        let mut state = SpringState3d::new();
        for _ in 0..200 {
            let mut pose = rig.setup_pose_eval();
            springs.step(&mut state, at(Vec3Fx::ZERO, root), &mut pose);
            let mut body = Skeleton3d::new();
            body.set_pose_override(Some(pose));
            // As it is drawn. It is so from the first tick on.
            let drawn = root.rotate(body.skin_matrices(&rig)[1].apply_vector(Vec3Fx::X));
            let flat = root.mul(model).rotate(Vec3Fx::X);
            let lower = Angle::atan2(drawn.cross(flat).length(), drawn.dot(flat));
            assert_near(lower.to_degrees_fx(), wanted.abs(), Fx::ratio(1, 20), "sag");
            assert!(wanted == Fx::ZERO || drawn.y < flat.y);
        }
    }
}

#[test]
fn a_loose_chain_hangs() {
    let rig = row(6);
    let loose = |bone| SpringBone3d {
        hertz: Fx::ratio(1, 10),
        damping: Fx::from_int(4),
        gravity: Fx::ratio(98, 10),
        ..spring(bone)
    };
    let springs = SpringRig3d::new(&rig, 60, (1..6).map(loose)).unwrap();
    let mut state = SpringState3d::new();
    let mut pose = rig.setup_pose_eval();
    springs.step(&mut state, still(), &mut pose);
    for bone in 1..6 {
        let d = pose.world_rot(Bone3dId(bone)).rotate(Vec3Fx::X);
        assert!(d.dot(DOWN) > Fx::ratio(99, 100), "{bone}: {d:?}");
    }
}

#[test]
fn a_running_character_trails_as_much_as_drag_says() {
    let rig = row(2);
    // A bone that points up, and 3 units a second along x.
    let mut clip = rig.setup_pose_eval();
    clip.local[1].rot = turn(Vec3Fx::Z, 90);
    let lean = |drag: Fx, from: Vec3Fx| {
        let springs = SpringRig3d::new(&rig, 60, [SpringBone3d { drag, ..spring(1) }]).unwrap();
        let (mut state, mut place) = (SpringState3d::new(), from);
        let mut pose = clip.clone();
        for _ in 0..600 {
            pose = clip.clone();
            springs.step(&mut state, at(place, QuatFx::IDENTITY), &mut pose);
            place.x += Fx::ratio(3, 60);
        }
        (rise(&pose, 1) - Fx::from_int(90), pose == clip)
    };
    // 2 * damping * speed / (2 pi * hertz) is 0.1432 behind, less the way of half a tick, 0.025, since a tick follows where
    // the bone is at its end. On a bone of a half that is 13.3 degrees.
    let whole = lean(Fx::ONE, Vec3Fx::ZERO).0;
    assert_near(whole, Fx::ratio(1330, 100), Fx::ratio(1, 10), "all of it");
    let half = lean(Fx::ratio(1, 2), Vec3Fx::ZERO).0;
    assert_near(half, Fx::ratio(674, 100), Fx::ratio(1, 10), "half of it");
    assert!(lean(Fx::ZERO, Vec3Fx::ZERO).1, "none of it");
    let far = Vec3Fx::splat(Fx::from_int(20_000));
    assert_near(lean(Fx::ONE, far).0, whole, Fx::ratio(1, 50), "far away");
}

#[test]
fn a_character_that_turns_leaves_its_springs_behind() {
    let rig = row(2);
    let swing = |drag: Fx| {
        let springs = SpringRig3d::new(&rig, 60, [SpringBone3d { drag, ..spring(1) }]).unwrap();
        let mut state = SpringState3d::new();
        springs.step(&mut state, still(), &mut rig.setup_pose_eval());
        let mut pose = rig.setup_pose_eval();
        let root = at(Vec3Fx::ZERO, turn(Vec3Fx::Z, 30));
        springs.step(&mut state, root, &mut pose);
        (rise(&pose, 1), pose == rig.setup_pose_eval())
    };
    // The bone starts half a unit from where the character turns, so its end is left behind twice as far.
    let left = swing(Fx::ONE).0;
    assert!(left < -Fx::from_int(40), "{left:?}");
    assert!(swing(Fx::ZERO).1);
}

/// Shakes a chain of three for `ticks`.
fn shaken(springs: &SpringRig3d, rig: &SkeletonData3d, ticks: i32) -> SpringState3d {
    let mut state = SpringState3d::new();
    for tick in 0..ticks {
        let mut pose = rig.setup_pose_eval();
        pose.local[0].rot = turn(Vec3Fx::Z, (tick * 23) % 70);
        springs.step(&mut state, still(), &mut pose);
    }
    state
}

#[test]
fn after_a_reset_nothing_swings_and_after_a_teleport_it_goes_on() {
    let rig = row(4);
    let heavy = |bone| SpringBone3d {
        gravity: Fx::from_int(10),
        ..spring(bone)
    };
    let springs = SpringRig3d::new(&rig, 60, (1..4).map(heavy)).unwrap();
    let elsewhere = at(Vec3Fx::splat(Fx::from_int(500)), turn(Vec3Fx::Y, 90));
    let step = |state: &mut SpringState3d, root: Pose3d| {
        let mut pose = rig.setup_pose_eval();
        pose.local[2].rot = turn(Vec3Fx::Y, 35);
        springs.step(state, root, &mut pose);
        pose
    };

    let mut state = shaken(&springs, &rig, 37);
    state.reset();
    let first = step(&mut state, elsewhere);
    assert_eq!(first, step(&mut SpringState3d::new(), elsewhere));
    for tick in 0..100 {
        assert_eq!(step(&mut state, elsewhere), first, "{tick}");
    }

    let (mut stays, mut goes) = (shaken(&springs, &rig, 37), shaken(&springs, &rig, 37));
    goes.teleport(elsewhere);
    for _ in 0..50 {
        assert_eq!(step(&mut stays, still()), step(&mut goes, elsewhere));
    }
}

#[test]
fn the_bound_of_a_spring_and_the_limit_of_its_joint_hold() {
    let rig = row(3);
    let tight = |bone| SpringBone3d {
        max_angle: Angle::from_degrees(25),
        ..spring(bone)
    };
    let springs = SpringRig3d::new(&rig, 60, [tight(1), tight(2)]).unwrap();
    let hinge = JointLimit3d::hinge(Vec3Fx::Z, -10, 60);
    let limits = JointLimits3d::new(&rig, [(Bone3dId(2), hinge)]).unwrap();
    let (mut state, mut at_bound, mut at_limit) = (SpringState3d::new(), 0, 0);
    let slack = Fx::ratio(1, 20);
    for tick in 0..600 {
        let mut pose = rig.setup_pose_eval();
        pose.local[0].rot = turn(Vec3Fx::new(Fx(tick * 100), Fx::ONE, Fx::ONE), tick * 31);
        springs.step(&mut state, still(), &mut pose);
        for bone in [1, 2] {
            let d = pose.local[bone].rot.rotate(Vec3Fx::X);
            let off = Angle::atan2(d.cross(Vec3Fx::X).length(), d.x).to_degrees_fx();
            assert!(off < Fx::from_int(25) + slack, "{tick} {bone}: {off:?}");
            at_bound += i32::from(off > Fx::from_int(25) - slack);
        }
        let swung = pose.local[2].rot;
        limits.clamp(&rig, &mut pose);
        at_limit += i32::from(pose.local[2].rot != swung);
        let d = pose.local[2].rot.rotate(Vec3Fx::X);
        let bend = Angle::atan2(d.y, d.x).to_degrees_fx();
        assert!(d.z.abs() < Fx::ratio(1, 500) && bend > -Fx::from_int(10) - slack);
    }
    assert!(at_bound > 100 && at_limit > 100, "{at_bound} {at_limit}");
}

#[test]
fn the_twist_of_a_bone_is_that_of_the_clip() {
    let rig = row(2);
    let springs = SpringRig3d::new(&rig, 60, [spring(1)]).unwrap();
    let mut state = SpringState3d::new();
    for degrees in [0, 40, 80, 120] {
        let mut pose = rig.setup_pose_eval();
        pose.local[1].rot = turn(Vec3Fx::X, degrees);
        let clip = pose.clone();
        springs.step(&mut state, still(), &mut pose);
        assert_eq!(pose, clip);
    }
}
