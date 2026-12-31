//! Wind pushes the springs that feel it, as gravity would, and gusts go by the tick and the bone alone.

use fixed::{Affine3, Angle, Fx, QuatFx, StateHash, Vec3Fx, WorldPos3};
use game::StateHasher;
use game::d3::Pose3d;
use skel3d::{
    Bone3dId, BoneData3d, Pose3dEval, SkeletonData3d, SpringBone3d, SpringCollider3d, SpringFeel3d,
    SpringRig3d, SpringState3d, Wind3d,
};

fn turn(axis: Vec3Fx, degrees: i32) -> QuatFx {
    QuatFx::from_axis_angle(axis, Angle::from_degrees(degrees))
}

fn blow(x: i32, y: i32, z: i32) -> Vec3Fx {
    Vec3Fx::new(Fx::from_int(x), Fx::from_int(y), Fx::from_int(z))
}

/// `links` bones that hang in a row from bone 0, each half a unit long.
fn row(links: u16) -> SkeletonData3d {
    let bone = |i: u16| BoneData3d {
        name: format!("b{i}"),
        parent: i.checked_sub(1).map(Bone3dId),
        rest_pos: Vec3Fx::new(Fx::ZERO, -Fx::ratio(1, 2), Fx::ZERO),
        rest_rot: QuatFx::IDENTITY,
        rest_scale: Vec3Fx::ONE,
        inverse_bind: Affine3::IDENTITY,
    };
    SkeletonData3d::new((0..=links).map(bone).collect()).unwrap()
}

fn spring(bone: u16) -> SpringBone3d {
    SpringBone3d {
        hertz: Fx::ONE,
        max_angle: Angle::from_degrees(170),
        drag: Fx::ONE,
        ..SpringBone3d::new(Bone3dId(bone))
    }
}

fn feel(bone: u16, wind: Fx) -> SpringFeel3d {
    SpringFeel3d {
        wind,
        ..SpringFeel3d::new(Bone3dId(bone))
    }
}

fn springs(rig: &SkeletonData3d, wind: Fx) -> SpringRig3d {
    let links = || 1..rig.bones().len() as u16;
    let springs = SpringRig3d::new(rig, 60, links().map(spring)).unwrap();
    springs
        .feeling(rig, links().map(|b| feel(b, wind)))
        .unwrap()
}

fn facing(degrees: i32) -> Pose3d {
    let pos = WorldPos3::ORIGIN;
    let rot = turn(Vec3Fx::Y, degrees);
    Pose3d { pos, rot }
}

fn hash(state: &SpringState3d) -> StateHash {
    let mut h = StateHasher::new();
    state.hash_into(&mut h);
    h.finish()
}

/// The pose after `ticks`.
fn after(
    rig: &SkeletonData3d,
    springs: &SpringRig3d,
    root: Pose3d,
    ticks: u64,
    wind: impl Fn(u64) -> Wind3d,
) -> (Pose3dEval, SpringState3d) {
    let mut state = SpringState3d::new();
    let mut pose = rig.setup_pose_eval();
    for tick in 0..ticks {
        pose = rig.setup_pose_eval();
        springs.step_in_wind(&mut state, root, &mut pose, &wind(tick));
    }
    (pose, state)
}

fn apart(a: &Pose3dEval, b: &Pose3dEval) -> Fx {
    let each = a.local.iter().zip(&b.local);
    each.map(|(a, b)| a.rot.angle_between(b.rot).to_degrees_fx().abs())
        .max()
        .unwrap()
}

#[test]
fn a_spring_that_feels_no_wind_and_one_in_still_air_keep_their_bits() {
    let rig = row(3);
    let storm = Wind3d::steady(blow(90, -40, 7)).gusting(Fx::ONE, 5);
    let run = |springs: &SpringRig3d, wind: Option<Wind3d>| {
        let mut state = SpringState3d::new();
        let mut poses = Vec::new();
        for tick in 0..90 {
            let mut pose = rig.setup_pose_eval();
            let root = facing(tick * 5);
            match wind {
                Some(wind) => springs.step_in_wind(&mut state, root, &mut pose, &wind),
                None => springs.step(&mut state, root, &mut pose),
            }
            poses.push(pose);
        }
        (poses, state)
    };
    let plain = SpringRig3d::new(&rig, 60, (1..4).map(spring)).unwrap();
    let alone = run(&plain, None);
    assert_eq!(run(&plain, Some(storm)), alone);
    assert_eq!(run(&springs(&rig, Fx::ZERO), Some(storm)), alone);
    assert_eq!(run(&springs(&rig, Fx::ONE), None), alone);
    let calm = Wind3d::steady(Vec3Fx::ZERO).gusting(Fx::ONE, 9);
    assert_eq!(run(&springs(&rig, Fx::ONE), Some(calm)), alone);
    assert_ne!(run(&springs(&rig, Fx::ONE), Some(storm)), alone);
}

#[test]
fn wind_leans_a_bone_as_gravity_does_whatever_way_the_character_faces() {
    // Turned on its side, a bone has gravity across it.
    let mut lying = row(1);
    let mut bones = lying.bones().to_vec();
    bones[0].rest_rot = turn(Vec3Fx::Z, 90);
    lying = SkeletonData3d::new(bones).unwrap();
    let heavy = SpringBone3d {
        gravity: Fx::from_int(8),
        ..spring(1)
    };
    let heavy = SpringRig3d::new(&lying, 60, [heavy]).unwrap();
    let blown = springs(&lying, Fx::ONE);
    let half = springs(&lying, Fx::ratio(1, 2));
    let still = |_| Wind3d::default();
    for degrees in [0, 70, 200] {
        let root = facing(degrees);
        let wanted = after(&lying, &heavy, root, 1_500, still).0;
        let down = |_| Wind3d::steady(blow(0, -8, 0));
        let is = after(&lying, &blown, root, 1_500, down).0;
        assert!(apart(&is, &wanted) < Fx::ratio(1, 100));
        assert!(apart(&is, &lying.setup_pose_eval()) > Fx::from_int(10));
        let twice = |_| Wind3d::steady(blow(0, -16, 0));
        let is = after(&lying, &half, root, 1_500, twice).0;
        assert!(apart(&is, &wanted) < Fx::ratio(1, 100));
    }
    // A wind along x in the world blows a hanging bone toward x in the world.
    let rig = row(1);
    for degrees in [0, 70, 200] {
        let east = |_| Wind3d::steady(blow(20, 0, 0));
        let (pose, state) = after(&rig, &springs(&rig, Fx::ONE), facing(degrees), 1_500, east);
        let own = pose.world_rot(Bone3dId(1)).rotate(Vec3Fx::Y.neg());
        let way = turn(Vec3Fx::Y, degrees).rotate(own);
        assert!(way.x > Fx::ratio(1, 3) && way.z.abs() < Fx::ratio(1, 200));
        // And there it lies still.
        let more = after(&rig, &springs(&rig, Fx::ONE), facing(degrees), 1_700, east);
        assert_eq!(more, (pose, state));
    }
}

#[test]
fn a_gust_goes_by_the_tick_and_the_bone_and_by_nothing_else() {
    let rig = row(4);
    let springs = springs(&rig, Fx::ONE);
    let push = blow(12, 0, 0);
    // How each bone leans in a new state, which starts where the wind of its first tick wants it.
    let leans = |gust: Fx, tick: u64| -> Vec<Fx> {
        let (pose, _) = after(&rig, &springs, facing(0), 1, |_| {
            Wind3d::steady(push).gusting(gust, tick)
        });
        let way = |b: u16| pose.world_rot(Bone3dId(b)).rotate(Vec3Fx::Y.neg());
        (1..5)
            .map(|b| Angle::atan2(way(b).x, -way(b).y).to_degrees_fx())
            .collect()
    };
    // One leans on from where the one above it does, so each has its own full lean.
    let full = leans(Fx::ZERO, 0);
    assert!(full.iter().all(|&l| l > Fx::from_int(10)), "{full:?}");
    let slack = Fx::ratio(1, 50);
    let mut least = vec![Fx::from_int(90); 4];
    let mut most = vec![Fx::ZERO; 4];
    for tick in 0..600 {
        let now = leans(Fx::ONE, tick);
        // The same tick is the same gust, and it comes again after ten seconds.
        assert_eq!(leans(Fx::ONE, tick), now);
        assert_eq!(leans(Fx::ONE, tick + 600_000), now);
        for (i, lean) in now.iter().enumerate() {
            assert!((-slack..=full[i] + slack).contains(lean), "{tick}: {now:?}");
            least[i] = least[i].min(*lean);
            most[i] = most[i].max(*lean);
        }
        // Half of a gust leaves more than none of it does.
        let half = leans(Fx::ratio(1, 2), tick);
        assert!((0..4).all(|i| half[i] + slack >= now[i]), "{half:?}");
    }
    assert!(least[0] < full[0] / Fx::from_int(8), "{least:?}");
    for i in 0..4 {
        assert!(least[i] < full[i] / Fx::from_int(2), "{least:?}");
        assert!(most[i] > full[i] * Fx::ratio(7, 8), "{most:?}");
    }
    // Each bone is somewhere else in it.
    let now = leans(Fx::ONE, 100);
    assert!((1..4).all(|i| now[i] != now[i - 1]), "{now:?}");
    // The last tick there is, and settings that make no sense.
    leans(Fx(i32::MAX), u64::MAX);
    assert_eq!(leans(-Fx::ONE, 7), full);
}

#[test]
fn a_cloth_that_the_wind_presses_on_a_leg_lies_still() {
    let rig = row(4);
    let made = springs(&rig, Fx::ONE);
    let top = Vec3Fx::new(Fx::ratio(3, 10), Fx::ZERO, Fx::ZERO);
    let leg = SpringCollider3d::capsule(Bone3dId(0), top, top.add(blow(0, -3, 0)), Fx::ratio(1, 5));
    let feels = (1..5).map(|b| SpringFeel3d {
        groups: 1,
        radius: Fx::ratio(1, 50),
        ..feel(b, Fx::ONE)
    });
    let made = made.with_colliders(&rig, [leg]).unwrap();
    let made = made.feeling(&rig, feels).unwrap();
    let east = |_| Wind3d::steady(blow(20, 0, 0));
    let first = after(&rig, &made, facing(0), 900, east);
    assert_eq!(after(&rig, &made, facing(0), 1_500, east), first);
    let free = after(&rig, &springs(&rig, Fx::ONE), facing(0), 900, east);
    assert!(apart(&first.0, &free.0) > Fx::from_int(5));
}

#[test]
fn how_much_a_spring_feels_is_brought_into_its_range_saved_and_hashed() {
    let rig = row(1);
    let hash = |springs: &SpringRig3d| {
        let mut h = StateHasher::new();
        springs.hash_into(&mut h);
        h.finish()
    };
    let of = |wind| springs(&rig, wind);
    assert_eq!(of(Fx(i32::MIN)), of(Fx::ZERO));
    assert_eq!(of(Fx(i32::MAX)), of(Fx::from_int(10)));
    let plain = SpringRig3d::new(&rig, 60, [spring(1)]).unwrap();
    assert_eq!(hash(&of(Fx::ZERO)), hash(&plain));
    assert_ne!(hash(&of(Fx::ONE)), hash(&plain));
    assert_ne!(hash(&of(Fx::ONE)), hash(&of(Fx::from_int(2))));
    let saved = serde_json::to_string(&of(Fx::ONE)).unwrap();
    assert_eq!(
        serde_json::from_str::<SpringRig3d>(&saved).unwrap(),
        of(Fx::ONE)
    );
    // A damaged one is no trouble.
    for bad in [i64::MIN, -1, i64::MAX] {
        let mut other = serde_json::to_value(of(Fx::ONE)).unwrap();
        other["tick_rate"] = (bad as u32).into();
        other["springs"][0]["lean"] = bad.into();
        other["springs"][0]["wind"] = (bad as i32).into();
        let other: SpringRig3d = serde_json::from_value(other).unwrap();
        let storm = Vec3Fx::splat(Fx(i32::MIN));
        after(&rig, &other, facing(9), 20, |tick| {
            Wind3d::steady(storm).gusting(Fx::ONE, tick << 40)
        });
    }
}

#[test]
fn a_run_in_the_wind_is_the_same_on_every_machine_and_across_a_save() {
    let rig = row(4);
    let springs = springs(&rig, Fx::ratio(7, 10));
    let wind = |tick| Wind3d::steady(blow(9, 1, -14)).gusting(Fx::ratio(2, 3), tick);
    let run = |save: Option<u64>| {
        let mut state = SpringState3d::new();
        for tick in 0..240 {
            if save == Some(tick) {
                let text = serde_json::to_string(&state).unwrap();
                state = serde_json::from_str(&text).unwrap();
            }
            let mut pose = rig.setup_pose_eval();
            let root = facing(tick as i32 * 2);
            springs.step_in_wind(&mut state, root, &mut pose, &wind(tick));
        }
        hash(&state)
    };
    assert_eq!(run(Some(77)), run(None));
    assert_eq!(
        run(None),
        StateHash {
            a: 2040759118,
            b: 37035858
        }
    );
}
