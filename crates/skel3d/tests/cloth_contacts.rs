//! Colliders that stand still push a cloth (cloth contract, CLO-17, CLO-18 and CLO-31).

mod cloth_kit;

use cloth_kit::{apart, at, curtain, places, ring, saved_points, still, turned, vec};
use fixed::{Affine3, Fx, StateHash, Vec3Fx, WorldPos3};
use game::StateHasher;
use skel3d::{
    Bone3dId, ClothCollider3d, ClothFeel3d, ClothRig3d, ClothSheet3d, ClothState3d, ClothWorld3d,
    SkeletonData3d, SpringCollider3d, WorldCollider3d,
};

type P = [f64; 3];

/// The bone of the kit on which nothing hangs.
const SPARE: Bone3dId = Bone3dId(1);

fn touchy() -> ClothFeel3d {
    ClothFeel3d {
        gravity: Fx::from_int(5),
        radius: Fx::ratio(1, 10),
        groups: 1,
        ..ClothFeel3d::cloak()
    }
}

fn less(a: P, b: P) -> P {
    [0, 1, 2].map(|i| a[i] - b[i])
}

fn dot(a: P, b: P) -> f64 {
    (0..3).map(|i| a[i] * b[i]).sum()
}

fn on(a: P, b: P, share: f64) -> P {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * share)
}

/// How far two lines are apart, by looking closer and closer.
fn between(a: [P; 2], b: [P; 2]) -> f64 {
    let to_line = |p: P| {
        let way = less(b[1], b[0]);
        let share = dot(less(p, b[0]), way) / dot(way, way).max(1e-12);
        apart(p, on(b[0], b[1], share.clamp(0.0, 1.0)))
    };
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..60 {
        let (p, q) = (low + (high - low) / 3.0, high - (high - low) / 3.0);
        if to_line(on(a[0], a[1], p)) < to_line(on(a[0], a[1], q)) {
            high = q;
        } else {
            low = p;
        }
    }
    to_line(on(a[0], a[1], low))
}

/// The ways of a sheet of `rows` rows of `links` bones, down and across.
fn ways(rows: usize, links: usize, closed: bool) -> Vec<[usize; 2]> {
    let point = |r: usize, k: usize| r % rows * (links + 1) + k;
    let mut all = Vec::new();
    for r in 0..rows {
        for k in 0..links {
            all.push([point(r, k), point(r, k + 1)]);
            if closed || r + 1 < rows {
                all.push([point(r, k + 1), point(r + 1, k + 1)]);
            }
        }
    }
    all
}

fn nearest(state: &ClothState3d, ways: &[[usize; 2]], collider: [P; 2]) -> f64 {
    let at = places(state);
    let far = ways.iter().map(|w| between(w.map(|i| at[i]), collider));
    far.fold(f64::MAX, f64::min)
}

fn real([x, y, z]: [i32; 3]) -> P {
    [x, y, z].map(|c| f64::from(c) / 100.0)
}

fn v([x, y, z]: [i32; 3]) -> Vec3Fx {
    vec(x, y, z)
}

fn world(key: u64, ends: [[i32; 3]; 2], radius: Fx) -> ClothCollider3d {
    let [from, to] = ends.map(|p| WorldPos3::ORIGIN.offset(v(p)));
    let shape = WorldCollider3d {
        from,
        to,
        radius,
        groups: 1,
    };
    ClothCollider3d { key, shape }
}

fn made((rig, sheet): &(SkeletonData3d, ClothSheet3d), own: &[SpringCollider3d]) -> ClothRig3d {
    let cloth = ClothRig3d::new(rig, 60, vec![sheet.clone()]).unwrap();
    cloth.with_colliders(rig, own.to_vec()).unwrap()
}

fn run(
    cloth: &ClothRig3d,
    rig: &SkeletonData3d,
    colliders: &[ClothCollider3d],
    ticks: usize,
) -> ClothState3d {
    let mut state = ClothState3d::new();
    let world = ClothWorld3d {
        colliders,
        ..ClothWorld3d::default()
    };
    for _ in 0..ticks {
        cloth.step(&mut state, still(), &mut rig.setup_pose_eval(), world);
    }
    state
}

fn hash(state: &ClothState3d) -> StateHash {
    let mut h = StateHasher::new();
    state.hash_into(&mut h);
    h.finish()
}

/// Two shapes that reach into the front of a ring, whose first row hangs at half a unit along Z.
const BALL: [[i32; 3]; 2] = [[0, 40, 65], [0, 40, 65]];
const BAR: [[i32; 3]; 2] = [[-100, 35, 60], [100, 45, 60]];

#[test]
fn a_ball_and_a_capsule_on_a_bone_push_it_out() {
    let given = ring(12, 3, touchy());
    let all = ways(12, 3, true);
    for ends in [BALL, BAR] {
        let line = ends.map(real);
        let radius = Fx::ratio(1, 5);
        let free = run(&made(&given, &[]), &given.0, &[], 300);
        assert!(nearest(&free, &all, line) < 0.17);
        let own = SpringCollider3d::capsule(SPARE, v(ends[0]), v(ends[1]), radius);
        let own = run(&made(&given, &[own]), &given.0, &[], 300);
        let near = nearest(&own, &all, line);
        assert!(near > 0.29, "{ends:?}: {near}");
        // It was moved in front of it and not through it.
        assert!(places(&own)[2][2] < 0.45);
        // The same shape in the world is the same to the bit.
        let cloth = made(&given, &[]);
        let there = run(&cloth, &given.0, &[world(9, ends, radius)], 300);
        assert_eq!(saved_points(&there), saved_points(&own));
    }
}

#[test]
fn what_fits_between_two_rows_does_not_get_through() {
    // Rows 0.2 apart, and a ball of a radius of 0.03 between the first two, with a thin cloth.
    let feel = ClothFeel3d {
        radius: Fx::ratio(1, 50),
        ..touchy()
    };
    let given = curtain(3, 3, feel);
    let ball = [[10, 42, 2]; 2];
    let state = run(
        &made(&given, &[]),
        &given.0,
        &[world(1, ball, Fx::ratio(3, 100))],
        200,
    );
    let near = nearest(&state, &ways(3, 3, false), ball.map(real));
    assert!(near > 0.048, "{near}");
    // Loose rows do not feel it: only the way across does.
    let strip = |r: usize| ClothSheet3d {
        rows: vec![given.1.rows[r].clone()],
        ..given.1.clone()
    };
    let cloth = ClothRig3d::new(&given.0, 60, vec![strip(0), strip(1)]).unwrap();
    let ball = [world(1, ball, Fx::ratio(3, 100))];
    let loose = run(&cloth, &given.0, &ball, 200);
    assert_eq!(
        saved_points(&loose),
        saved_points(&run(&cloth, &given.0, &[], 200))
    );
}

#[test]
fn a_way_across_the_middle_line_gets_out() {
    // The bar runs through the middle of the rows, a little in front of them.
    let feel = ClothFeel3d {
        back: [Fx::from_int(9); 2],
        ..touchy()
    };
    let given = curtain(3, 3, feel);
    let all = ways(3, 3, false);
    let line = [[-60, 55, 1], [60, 55, 2]];
    let bar = [world(1, line, Fx::ratio(1, 10))];
    let state = run(&made(&given, &[]), &given.0, &bar, 300);
    let near = nearest(&state, &all, line.map(real));
    assert!(near > 0.19, "{near}");
}

#[test]
fn a_way_that_lies_on_the_middle_line_goes_out() {
    // A ribbon that did not move, with a bar exactly through its middle: nothing says where it came from.
    let feel = ClothFeel3d {
        gravity: Fx::ZERO,
        ..touchy()
    };
    for out in [vec(0, 0, 100), vec(0, 0, -100)] {
        let (rig, mut sheet) = curtain(1, 1, feel);
        sheet.rows[0].out = out;
        let line = [[-60, 85, 0], [60, 85, 0]];
        let bar = [world(1, line, Fx::ratio(1, 25))];
        let state = run(&made(&(rig.clone(), sheet), &[]), &rig, &bar, 100);
        let near = nearest(&state, &[[0, 1]], line.map(real));
        assert!(near > 0.135, "{near}");
        let front = places(&state)[1][2] * f64::from(out.z.signum());
        assert!(front > 0.1, "{:?}", places(&state));
    }
}

#[test]
fn a_capsule_of_200_units_pushes_as_a_short_one() {
    let given = ring(12, 3, touchy());
    let all = ways(12, 3, true);
    let long = [[-10_000, 40, 60], [10_000, 40, 60]];
    let short = [[-2_000, 40, 60], [2_000, 40, 60]];
    let [long, short] = [long, short].map(|ends| {
        let state = run(
            &made(&given, &[]),
            &given.0,
            &[world(1, ends, Fx::ratio(1, 5))],
            300,
        );
        assert!(nearest(&state, &all, ends.map(real)) > 0.29);
        state
    });
    for (a, b) in places(&long).iter().zip(places(&short)) {
        assert!(apart(*a, b) < 0.002, "{a:?} {b:?}");
    }
    // One that leans, with both ends far outside: moving its ends into the box would turn it.
    let ends = [[-15_000, -9_960, 60], [15_000, 10_040, 60]];
    let state = run(
        &made(&given, &[]),
        &given.0,
        &[world(1, ends, Fx::ratio(1, 5))],
        300,
    );
    assert!(nearest(&state, &all, ends.map(real)) > 0.28);
    // The longest that can be seen from here.
    let ends = [[-3_276_700, 40, 60], [3_276_700, 40, 60]];
    let state = run(
        &made(&given, &[]),
        &given.0,
        &[world(1, ends, Fx::ratio(1, 5))],
        300,
    );
    assert!(nearest(&state, &all, ends.map(real)) > 0.28);
}

#[test]
fn a_far_sphere_is_left_where_it_is() {
    // The cloth hangs near the edge of what it may reach.
    let feel = ClothFeel3d {
        gravity: Fx::ZERO,
        ..touchy()
    };
    let (rig, sheet) = curtain(3, 3, feel);
    let mut bones = rig.bones().to_vec();
    bones[0].rest_pos = vec(3_100, 0, 0);
    let given = (SkeletonData3d::new(bones).unwrap(), sheet);
    let cloth = made(&given, &[]);
    let free = run(&cloth, &given.0, &[], 20);
    let ball = |x: i32| world(1, [[x, 50, 0]; 2], Fx::from_int(16));
    // 16.1 is the reach. The first row but one is at 31.2, the last at 31.4, and the box ends at 48.1.
    for x in [4_760, 5_500, 100_000] {
        let state = run(&cloth, &given.0, &[ball(x)], 20);
        assert_eq!(saved_points(&state), saved_points(&free), "{x}");
    }
    let state = run(&cloth, &given.0, &[ball(4_730)], 20);
    assert_ne!(saved_points(&state), saved_points(&free));
}

#[test]
fn a_collider_of_another_group_changes_no_bit() {
    let given = ring(8, 3, touchy());
    let free = run(&made(&given, &[]), &given.0, &[], 100);
    let own = SpringCollider3d::sphere(SPARE, vec(0, 40, 60), Fx::ratio(1, 5)).in_groups(6);
    let cloth = made(&given, &[own]);
    let mut other = world(3, BALL, Fx::ratio(1, 5));
    other.shape.groups = 1 << 31;
    let state = run(&cloth, &given.0, &[other], 100);
    assert_eq!(state, free);
    assert_eq!(hash(&state), hash(&free));
    // A radius of 0 or less pushes nothing.
    for radius in [Fx::ZERO, Fx(-1), Fx(i32::MIN)] {
        let state = run(&cloth, &given.0, &[world(3, BAR, radius)], 100);
        assert_eq!(saved_points(&state), saved_points(&free));
    }
}

#[test]
fn a_sheet_only_feels_its_own_groups() {
    let (rig, sheet) = curtain(4, 3, touchy());
    let half = |from: usize, groups: u32| ClothSheet3d {
        rows: sheet.rows[from..from + 2].to_vec(),
        feel: ClothFeel3d {
            groups,
            ..sheet.feel
        },
        ..sheet.clone()
    };
    let cloth = ClothRig3d::new(&rig, 60, vec![half(0, 1), half(2, 2)]).unwrap();
    let bar = [world(1, [[-100, 40, 5], [100, 40, 5]], Fx::ratio(1, 10))];
    let (free, state) = (run(&cloth, &rig, &[], 60), run(&cloth, &rig, &bar, 60));
    assert_ne!(saved_points(&state)[..8], saved_points(&free)[..8]);
    assert_eq!(saved_points(&state)[8..], saved_points(&free)[8..]);
}

#[test]
fn the_order_of_the_list_does_not_matter_and_a_key_counts_once() {
    let given = ring(12, 3, touchy());
    let cloth = made(&given, &[]);
    let one = world(5, BALL, Fx::ratio(1, 5));
    let two = world(2, BAR, Fx::ratio(3, 20));
    let more = world(u64::MAX, [[30, 40, -45], [30, 0, -45]], Fx::ratio(1, 10));
    let all = run(&cloth, &given.0, &[one, two, more], 60);
    assert_eq!(run(&cloth, &given.0, &[more, one, two], 60), all);
    // The second with the same key is left out, wherever it stands.
    let same = ClothCollider3d { key: 5, ..more };
    let first = run(&cloth, &given.0, &[one, two], 60);
    assert_eq!(run(&cloth, &given.0, &[one, same, two], 60), first);
    assert_eq!(run(&cloth, &given.0, &[one, two, same], 60), first);
    assert_ne!(run(&cloth, &given.0, &[same, one, two], 60), first);
}

#[test]
fn a_collider_of_the_world_is_where_the_character_sees_it() {
    // The model was made lying down and at half size, and the character stands elsewhere and faces another way.
    let root = Affine3::from_trs(
        vec(20, 10, -30),
        turned(Vec3Fx::X, 90),
        Vec3Fx::splat(Fx::ratio(1, 2)),
    );
    let into = root.inverse().unwrap();
    let feel = ClothFeel3d {
        radius: Fx::ratio(1, 5),
        back: [Fx::from_int(9); 2],
        ..touchy()
    };
    let (rig, sheet) = curtain(3, 3, feel);
    let mut bones = rig.bones().to_vec();
    bones[0].rest_pos = into.translation;
    bones[0].rest_rot = fixed::QuatFx::look_rotation(into.cols[2].neg(), into.cols[1]);
    bones[0].rest_scale = Vec3Fx::splat(Fx::from_int(2));
    let lies = SkeletonData3d::new(bones)
        .unwrap()
        .with_root_transform(root);
    let cloth = ClothRig3d::new(&lies, 60, vec![sheet]).unwrap();
    let place = at(vec(1_234, -500, 777), 75);
    let line = [[-60, 40, 5], [60, 45, 5]];
    let [from, to] = line.map(|p| place.pos.offset(place.rot.rotate(v(p))));
    let shape = WorldCollider3d {
        from,
        to,
        radius: Fx::ratio(1, 10),
        groups: 1,
    };
    let colliders = [ClothCollider3d { key: 1, shape }];
    let mut state = ClothState3d::new();
    let mut pose = lies.setup_pose_eval();
    for _ in 0..300 {
        pose = lies.setup_pose_eval();
        let world = ClothWorld3d {
            colliders: &colliders,
            ..ClothWorld3d::default()
        };
        cloth.step(&mut state, place, &mut pose, world);
    }
    let end = |r: u16, k: u16| cloth_kit::units(root.apply(pose.world_pos(cloth_kit::id(r, k, 3))));
    for r in 0..3 {
        // The bar is at the height of the last bone but one, which starts at 0.7 and ends at 0.4.
        let near = between([end(r, 1), end(r, 2)], line.map(real));
        assert!((0.18..0.24).contains(&near), "{r}: {near}");
    }
}
