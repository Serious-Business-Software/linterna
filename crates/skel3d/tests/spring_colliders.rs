//! Spheres and capsules on bones keep the ends of springs out, and an end that lies on one lies still.

use fixed::{Affine3, Angle, Fx, QuatFx, StateHash, Vec3Fx, WorldPos3};
use game::StateHasher;
use game::d3::Pose3d;
use skel3d::{
    Bone3dId, BoneData3d, JointLimit3d, JointLimits3d, Pose3dEval, SkeletonData3d, SpringBone3d,
    SpringCollider3d, SpringFeel3d, SpringRig3d, SpringState3d,
};

const BODY: Bone3dId = Bone3dId(0);
const ARM: Bone3dId = Bone3dId(1);
const FIRST: u16 = 2;
const LINKS: u16 = 4;
/// What rounding and four rounds may leave of the way out.
const SLACK: Fx = Fx(40);

fn vec(x: i32, y: i32, z: i32) -> Vec3Fx {
    Vec3Fx::new(Fx::ratio(x, 100), Fx::ratio(y, 100), Fx::ratio(z, 100))
}

fn turn(axis: Vec3Fx, degrees: i32) -> QuatFx {
    QuatFx::from_axis_angle(axis, Angle::from_degrees(degrees))
}

/// A body with an arm, and a row of four bones of a quarter of a unit that hangs from (0, 1, 0).
fn rig() -> SkeletonData3d {
    let bone = |name: &str, parent: Option<u16>, rest_pos| BoneData3d {
        name: name.into(),
        parent: parent.map(Bone3dId),
        rest_pos,
        rest_rot: QuatFx::IDENTITY,
        rest_scale: Vec3Fx::ONE,
        inverse_bind: Affine3::IDENTITY,
    };
    let mut bones = vec![
        bone("body", None, Vec3Fx::ZERO),
        bone("arm", Some(0), vec(-50, 60, 0)),
        bone("cloth_0", Some(0), vec(0, 100, 0)),
    ];
    for i in 1..LINKS {
        bones.push(bone(
            &format!("cloth_{i}"),
            Some(FIRST + i - 1),
            vec(0, -25, 0),
        ));
    }
    SkeletonData3d::new(bones).unwrap()
}

fn links() -> impl Iterator<Item = Bone3dId> {
    (FIRST..FIRST + LINKS).map(Bone3dId)
}

fn spring(bone: Bone3dId) -> SpringBone3d {
    SpringBone3d {
        hertz: Fx::ONE,
        damping: Fx::ratio(3, 10),
        gravity: Fx::from_int(5),
        max_angle: Angle::from_degrees(120),
        drag: Fx::ONE,
        ..SpringBone3d::new(bone)
    }
}

fn thick(bone: Bone3dId) -> SpringFeel3d {
    SpringFeel3d {
        radius: Fx::ratio(2, 100),
        groups: 1,
        ..SpringFeel3d::new(bone)
    }
}

fn free(rig: &SkeletonData3d) -> SpringRig3d {
    SpringRig3d::new(rig, 60, links().map(spring)).unwrap()
}

fn among(rig: &SkeletonData3d, colliders: &[SpringCollider3d]) -> SpringRig3d {
    let springs = free(rig).with_colliders(rig, colliders.iter().copied());
    springs.unwrap().feeling(rig, links().map(thick)).unwrap()
}

fn at(pos: Vec3Fx, rot: QuatFx) -> Pose3d {
    let pos = WorldPos3::ORIGIN.offset(pos);
    Pose3d { pos, rot }
}

fn still() -> Pose3d {
    at(Vec3Fx::ZERO, QuatFx::IDENTITY)
}

fn place(rig: &SkeletonData3d, pose: &Pose3dEval, bone: Bone3dId) -> Affine3 {
    let own = pose.local[usize::from(bone.0)];
    let own = Affine3::from_trs(own.pos, own.rot, own.scale);
    let over = rig.bones()[usize::from(bone.0)].parent;
    over.map_or(own, |p| place(rig, pose, p).then(own))
}

/// How far the end of `bone` is from the middle of `c`.
fn distance(rig: &SkeletonData3d, pose: &Pose3dEval, bone: Bone3dId, c: &SpringCollider3d) -> Fx {
    let end = place(rig, pose, bone).apply(vec(0, -25, 0));
    let on = place(rig, pose, c.bone);
    let (from, to) = (on.apply(c.from), on.apply(c.to));
    let way = to.sub(from);
    let long = way.dot_wide(way);
    let along = end.sub(from).dot_wide(way).clamp(0, long);
    let share = if long == 0 {
        Fx::ZERO
    } else {
        Fx(((along << 16) / long) as i32)
    };
    end.sub(from.add(way.scale(share))).length()
}

fn assert_out(
    rig: &SkeletonData3d,
    pose: &Pose3dEval,
    colliders: &[SpringCollider3d],
    slack: Fx,
    tick: i32,
) {
    for c in colliders {
        for bone in links() {
            let (is, least) = (distance(rig, pose, bone, c), c.radius + Fx::ratio(2, 100));
            assert!(is >= least - slack, "{tick}: {bone:?} {is:?} in {c:?}");
        }
    }
}

fn hash(state: &SpringState3d) -> StateHash {
    let mut h = StateHasher::new();
    state.hash_into(&mut h);
    h.finish()
}

fn leg() -> SpringCollider3d {
    SpringCollider3d::capsule(BODY, vec(5, 80, 0), vec(15, -20, 0), Fx::ratio(12, 100))
}

#[test]
fn a_cloth_is_pushed_out_of_a_ball_and_a_leg_from_the_first_tick() {
    let rig = rig();
    let ball = SpringCollider3d::sphere(BODY, vec(3, 45, 2), Fx::ratio(20, 100));
    for collider in [ball, leg()] {
        let mut free_state = SpringState3d::new();
        let mut state = SpringState3d::new();
        let (alone, springs) = (free(&rig), among(&rig, &[collider]));
        let mut went_in = false;
        for tick in 0..200 {
            let root = at(vec(tick.min(60) * 3, 0, tick % 9), turn(Vec3Fx::Y, tick));
            let mut pose = rig.setup_pose_eval();
            alone.step(&mut free_state, root, &mut pose);
            went_in |= links().any(|b| distance(&rig, &pose, b, &collider) < collider.radius);
            let mut pose = rig.setup_pose_eval();
            springs.step(&mut state, root, &mut pose);
            assert_out(&rig, &pose, &[collider], SLACK, tick);
        }
        assert!(went_in, "it would not have gone in anyway");
    }
}

#[test]
fn an_arm_that_swings_through_takes_the_cloth_along() {
    let rig = rig();
    let arm = SpringCollider3d::capsule(ARM, Vec3Fx::ZERO, vec(0, -50, 0), Fx::ratio(10, 100));
    let springs = among(&rig, &[arm]);
    let mut state = SpringState3d::new();
    let mut furthest = Fx::ZERO;
    for tick in 0..240 {
        let mut pose = rig.setup_pose_eval();
        // Up to the cloth and past where it hangs, and back.
        let swing = Angle::from_degrees(tick * 3).sin();
        pose.local[1].rot = turn(Vec3Fx::Z, (swing.0 * 80) >> 16);
        springs.step(&mut state, still(), &mut pose);
        assert_out(&rig, &pose, &[arm], SLACK, tick);
        let low = place(&rig, &pose, Bone3dId(FIRST + 3)).apply(vec(0, -25, 0));
        furthest = furthest.max(low.x);
    }
    assert!(furthest > Fx::ratio(10, 100), "{furthest:?}");
}

/// Steps until nothing changes, and then on for 1,000 ticks in which no bit may.
fn comes_to_rest(rig: &SkeletonData3d, springs: &SpringRig3d, limits: &JointLimits3d) {
    let mut state = SpringState3d::new();
    let mut last = None;
    let mut calm = 0;
    for tick in 0..2_000 {
        // A push at the start, and then a character that stands.
        let root = at(vec(tick.min(20) * 4, 0, tick.min(20) * 2), QuatFx::IDENTITY);
        let mut pose = rig.setup_pose_eval();
        springs.step(&mut state, root, &mut pose);
        limits.clamp(rig, &mut pose);
        let now = Some((pose, state.clone()));
        if now == last {
            calm += 1;
        } else {
            assert!(tick < 900, "it still moves in tick {tick}");
            calm = 0;
        }
        last = now;
    }
    assert!(calm >= 1_000, "{calm}");
}

#[test]
fn an_end_that_lies_on_a_collider_does_not_move_a_bit() {
    let rig = rig();
    let none = JointLimits3d::default();
    let small = Fx::ratio(12, 100);
    let ball = SpringCollider3d::sphere(BODY, vec(3, 45, 2), Fx::ratio(20, 100));
    let below = SpringCollider3d::sphere(BODY, vec(1, 0, 1), Fx::ratio(30, 100));
    // Two between which a link is caught, a bed, and a pile of all of them.
    let left = SpringCollider3d::capsule(BODY, vec(-13, 60, -30), vec(-13, 60, 30), small);
    let right = SpringCollider3d::capsule(BODY, vec(14, 40, -30), vec(12, 40, 30), small);
    let sets = [
        vec![ball],
        vec![leg()],
        vec![below],
        vec![left, right],
        vec![ball, leg(), below, left, right],
    ];
    for set in &sets {
        comes_to_rest(&rig, &among(&rig, set), &none);
        // Limits and bounds that want it elsewhere.
        let cone = JointLimit3d::cone(Vec3Fx::Y.neg(), 8, 5);
        let limits = JointLimits3d::new(&rig, links().map(|b| (b, cone))).unwrap();
        comes_to_rest(&rig, &among(&rig, set), &limits);
        let tight = links().map(|b| SpringBone3d {
            max_angle: Angle::from_degrees(12),
            parent_drag: Fx::ratio(1, 2),
            ..spring(b)
        });
        let tight = SpringRig3d::new(&rig, 60, tight).unwrap();
        let tight = tight.with_colliders(&rig, set.iter().copied()).unwrap();
        let tight = tight.feeling(&rig, links().map(thick)).unwrap();
        comes_to_rest(&rig, &tight, &none);
    }
}

/// A ball that comes from the left at `speed` a tick: where the end of a hanging link and the ball are in the tick in which
/// the ball gets to it or past it.
fn meets(speed: Fx, begins: Fx) -> (Fx, Fx) {
    let rig = rig();
    let ball = SpringCollider3d::sphere(ARM, Vec3Fx::ZERO, Fx::ratio(8, 100));
    let last = Bone3dId(FIRST + LINKS - 1);
    let springs = SpringRig3d::new(&rig, 60, [spring(last)]).unwrap();
    let springs = springs.with_colliders(&rig, [ball]).unwrap();
    let springs = springs.feeling(&rig, [thick(last)]).unwrap();
    let mut state = SpringState3d::new();
    let mut x = begins;
    loop {
        let mut pose = rig.setup_pose_eval();
        pose.local[1].pos = Vec3Fx::new(x, Fx::ZERO, Fx::ZERO);
        springs.step(&mut state, still(), &mut pose);
        let end = place(&rig, &pose, last).apply(vec(0, -25, 0));
        if x + ball.radius + Fx::ratio(2, 100) > Fx::ZERO {
            return (end.x, x);
        }
        x += speed;
    }
}

#[test]
fn a_collider_slower_than_its_radius_in_a_tick_never_gets_past() {
    // With the thickness of the end the radius is a tenth.
    let starts = || (0..40).map(|i| -Fx::ratio(1, 2) - Fx::ratio(i, 200));
    for begins in starts() {
        let (end, ball) = meets(Fx::ratio(9, 100), begins);
        assert!(end > ball && end > Fx::ZERO, "{begins:?}: {end:?} {ball:?}");
    }
    // Past twice the radius some go through without a touch, which the docs say.
    let missed = |begins| meets(Fx::ratio(22, 100), begins).0 == Fx::ZERO;
    assert!(starts().any(missed));
}

#[test]
fn the_bound_of_a_spring_has_the_last_word() {
    let rig = rig();
    let wall = SpringCollider3d::sphere(BODY, vec(0, 60, 0), Fx::ratio(35, 100));
    let tight = links().map(|b| SpringBone3d {
        max_angle: Angle::from_degrees(20),
        ..spring(b)
    });
    let springs = SpringRig3d::new(&rig, 60, tight).unwrap();
    let springs = springs.with_colliders(&rig, [wall]).unwrap();
    let springs = springs.feeling(&rig, links().map(thick)).unwrap();
    let mut state = SpringState3d::new();
    for tick in 0..300 {
        let mut pose = rig.setup_pose_eval();
        springs.step(
            &mut state,
            at(vec(tick % 40, 0, 0), QuatFx::IDENTITY),
            &mut pose,
        );
        let off = pose.local[2].rot.angle_between(QuatFx::IDENTITY);
        assert!(off.to_degrees_fx() < Fx::from_int(20) + Fx::ratio(1, 10));
    }
}

#[test]
fn only_springs_with_a_group_of_the_collider_feel_it() {
    let rig = rig();
    let far = |tick: i32| at(vec(tick * 2, 0, 0), turn(Vec3Fx::Y, tick));
    let run = |springs: &SpringRig3d| {
        let mut state = SpringState3d::new();
        let step = |tick| {
            let mut pose = rig.setup_pose_eval();
            springs.step(&mut state, far(tick), &mut pose);
            pose
        };
        let poses: Vec<Pose3dEval> = (0..60).map(step).collect();
        (poses, hash(&state))
    };
    let alone = run(&free(&rig));
    let with = |collider: SpringCollider3d, groups: u32| {
        let springs = free(&rig).with_colliders(&rig, [collider]).unwrap();
        let feels = links().map(|b| SpringFeel3d { groups, ..thick(b) });
        run(&springs.feeling(&rig, feels).unwrap())
    };
    // To the bit as if there were none.
    let unfelt = free(&rig).with_colliders(&rig, [leg()]).unwrap();
    assert_eq!(run(&unfelt), alone);
    assert_eq!(with(leg(), 0), alone);
    assert_eq!(with(leg().in_groups(0b0110), 0b1001), alone);
    assert_ne!(with(leg().in_groups(0b0110), 0b0011), alone);
    // One on the bone itself or below it would push it for ever.
    let top = Bone3dId(FIRST);
    let own = |bone| SpringCollider3d::sphere(bone, vec(0, -20, 0), Fx::ratio(20, 100));
    for bone in [top, Bone3dId(FIRST + 3)] {
        let springs = free(&rig).with_colliders(&rig, [own(bone)]).unwrap();
        assert_eq!(run(&springs.feeling(&rig, [thick(top)]).unwrap()), alone);
    }
}

#[test]
fn a_radius_is_in_the_space_of_its_bone() {
    // The same body in hundredths under a bone that scales them.
    let small = rig();
    let mut bones = small.bones().to_vec();
    bones[0].rest_scale = Vec3Fx::splat(Fx::ratio(1, 4));
    for bone in &mut bones[1..] {
        bone.rest_pos = bone.rest_pos.scale(Fx::from_int(4));
    }
    let large = SkeletonData3d::new(bones).unwrap();
    let four = Fx::from_int(4);
    let c = leg();
    let big = SpringCollider3d {
        from: c.from.scale(four),
        to: c.to.scale(four),
        radius: c.radius * four,
        ..c
    };
    let fat = links().map(|b| SpringFeel3d {
        radius: thick(b).radius * four,
        ..thick(b)
    });
    let a = among(&small, &[c]);
    let b = free(&large).with_colliders(&large, [big]).unwrap();
    let b = b.feeling(&large, fat).unwrap();
    let (mut one, mut two) = (SpringState3d::new(), SpringState3d::new());
    for tick in 0..100 {
        let root = at(vec(tick * 2, 0, 0), QuatFx::IDENTITY);
        let (mut p, mut q) = (small.setup_pose_eval(), large.setup_pose_eval());
        a.step(&mut one, root, &mut p);
        b.step(&mut two, root, &mut q);
        for (p, q) in p.local[2..].iter().zip(&q.local[2..]) {
            let off = p.rot.angle_between(q.rot).to_degrees_fx().abs();
            assert!(off < Fx::ratio(1, 5), "{tick}: {off:?}");
        }
    }
}

/// The hash of every tick, going through a save before tick `save`.
fn run(save: Option<i32>) -> Vec<StateHash> {
    let rig = rig();
    let mut springs = among(&rig, &[leg()]);
    let mut state = SpringState3d::new();
    let mut hashes = Vec::new();
    for tick in 0..200 {
        if save == Some(tick) {
            let text = serde_json::to_string(&(&springs, &state)).unwrap();
            let back: (SpringRig3d, SpringState3d) = serde_json::from_str(&text).unwrap();
            assert_eq!(back, (springs, state));
            (springs, state) = back;
        }
        let mut pose = rig.setup_pose_eval();
        springs.step(
            &mut state,
            at(vec(tick * 3, 0, 0), turn(Vec3Fx::Y, tick * 2)),
            &mut pose,
        );
        hashes.push(hash(&state));
    }
    hashes
}

#[test]
fn a_run_is_the_same_twice_and_across_a_save() {
    let first = run(None);
    assert_eq!(run(None), first);
    for tick in [1, 90] {
        assert_eq!(run(Some(tick)), first, "saved before tick {tick}");
    }
}

#[test]
fn a_reset_and_a_teleport_leave_it_on_the_collider() {
    let rig = rig();
    let springs = among(&rig, &[leg()]);
    let mut state = SpringState3d::new();
    let mut rest = rig.setup_pose_eval();
    for _ in 0..3_000 {
        rest = rig.setup_pose_eval();
        springs.step(&mut state, still(), &mut rest);
    }
    // Put elsewhere, it lies as it lay.
    let far = at(vec(90_000, 0, -7_000), QuatFx::IDENTITY);
    state.teleport(far);
    let mut pose = rig.setup_pose_eval();
    springs.step(&mut state, far, &mut pose);
    assert_eq!(pose, rest);
    // Afresh, it starts outside and without a swing, as a new one does.
    state.reset();
    let (mut a, mut b) = (rig.setup_pose_eval(), rig.setup_pose_eval());
    springs.step(&mut state, far, &mut a);
    springs.step(&mut SpringState3d::new(), far, &mut b);
    assert_eq!(a, b);
    assert_out(&rig, &a, &[leg()], SLACK, 0);
}

#[test]
fn damaged_settings_are_no_trouble() {
    let rig = rig();
    let springs = among(&rig, &[leg()]);
    let saved = serde_json::to_value(&springs).unwrap();
    for bad in [i32::MIN, -1, 0, 1, i32::MAX] {
        let mut other = saved.clone();
        for c in other["colliders"].as_array_mut().unwrap() {
            for field in ["from", "to"] {
                c[field] = serde_json::json!([bad, bad, bad]);
            }
            c["radius"] = bad.into();
        }
        for s in other["springs"].as_array_mut().unwrap() {
            (s["radius"], s["length"]) = (bad.into(), bad.into());
            s["touches"] = serde_json::json!([bad.max(0), i32::MAX]);
        }
        let mut lists = other.clone();
        lists["touches"] = serde_json::json!([u32::MAX, 0, 7]);
        for s in lists["springs"].as_array_mut().unwrap() {
            s["touches"] = serde_json::json!([0, 3]);
        }
        let mut body = saved.clone();
        body["colliders"][0]["bone"] = 60_000.into();
        for damaged in [other, lists, body] {
            let springs: SpringRig3d = serde_json::from_value(damaged).unwrap();
            let mut state = SpringState3d::new();
            for tick in 0..20 {
                let mut pose = rig.setup_pose_eval();
                springs.step(
                    &mut state,
                    at(vec(tick, tick, 0), QuatFx::IDENTITY),
                    &mut pose,
                );
            }
        }
    }
}
