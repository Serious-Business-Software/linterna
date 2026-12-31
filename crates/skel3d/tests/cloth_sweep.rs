//! Colliders that move push a cloth where they went through it (cloth contract, CLO-18, CLO-19, CLO-23 and CLO-24).

mod cloth_kit;

use cloth_kit::{apart, at, curtain, places, ring, saved_points, still, turned, units, vec};
use fixed::{Fx, StateHash, Vec3Fx, WorldPos3};
use game::StateHasher;
use game::d3::Pose3d;
use skel3d::{
    Bone3dId, ClothCollider3d, ClothFeel3d, ClothRig3d, ClothSheet3d, ClothState3d, ClothWorld3d,
    SkeletonData3d, SpringCollider3d, WorldCollider3d,
};

type P = [f64; 3];

const SPARE: Bone3dId = Bone3dId(1);

fn touchy() -> ClothFeel3d {
    ClothFeel3d {
        gravity: Fx::from_int(5),
        radius: Fx::ratio(1, 10),
        groups: 1,
        ..ClothFeel3d::cloak()
    }
}

fn capsule(key: u64, ends: [Vec3Fx; 2], radius: Fx) -> ClothCollider3d {
    let [from, to] = ends.map(|p| WorldPos3::ORIGIN.offset(p));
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

fn step(
    cloth: &ClothRig3d,
    rig: &SkeletonData3d,
    state: &mut ClothState3d,
    root: Pose3d,
    colliders: &[ClothCollider3d],
) {
    let world = ClothWorld3d {
        colliders,
        ..ClothWorld3d::default()
    };
    cloth.step(state, root, &mut rig.setup_pose_eval(), world);
}

fn hash(state: &ClothState3d) -> StateHash {
    let mut h = StateHasher::new();
    state.hash_into(&mut h);
    h.finish()
}

fn less(a: P, b: P) -> P {
    [0, 1, 2].map(|i| a[i] - b[i])
}

fn dot(a: P, b: P) -> f64 {
    (0..3).map(|i| a[i] * b[i]).sum()
}

fn cross(a: P, b: P) -> P {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn on(a: P, b: P, share: f64) -> P {
    [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * share)
}

/// Whether two lines pass through each other while their ends go evenly from the first place to the second.
fn pass(way: [[P; 2]; 2], bar: [[P; 2]; 2]) -> bool {
    let when = |t: f64| {
        let end = |l: [[P; 2]; 2], i: usize| on(l[0][i], l[1][i], t);
        [end(way, 0), end(way, 1), end(bar, 0), end(bar, 1)]
    };
    let volume = |t: f64| {
        let [a, b, c, d] = when(t);
        dot(cross(less(b, a), less(d, c)), less(c, a))
    };
    (0..8).any(|part| {
        let (mut low, mut high) = (f64::from(part) / 8.0, f64::from(part + 1) / 8.0);
        let from = volume(low);
        if from * volume(high) >= 0.0 {
            return false;
        }
        for _ in 0..40 {
            let half = (low + high) / 2.0;
            if volume(half) * from > 0.0 {
                low = half;
            } else {
                high = half;
            }
        }
        let [a, b, c, d] = when(low);
        let (u, v, w) = (less(b, a), less(d, c), less(c, a));
        let n = cross(u, v);
        let square = dot(n, n);
        let shares = [dot(cross(w, v), n) / square, dot(cross(w, u), n) / square];
        square > 1e-18 && shares.iter().all(|s| (0.0..=1.0).contains(s))
    })
}

const ROWS: usize = 28;
const LINKS: usize = 7;

/// A flat ring as a shroud has it: 2.4 units wide, 0.84 deep and 2.1 long, with its rows evenly along its rim.
fn shroud() -> (SkeletonData3d, ClothSheet3d) {
    let rim = |turn: f64| [1.2 * turn.sin(), 0.42 * turn.cos()];
    let mut far = vec![0.0];
    for i in 1..=4_000 {
        let [a, b] = [i - 1, i].map(|i| rim(f64::from(i) * std::f64::consts::TAU / 4_000.0));
        far.push(far[far.len() - 1] + (a[0] - b[0]).hypot(a[1] - b[1]));
    }
    let row_at = |r: usize| {
        let to = far[4_000] * r as f64 / ROWS as f64;
        let i = far.iter().position(|f| *f >= to).unwrap();
        let [x, z] = rim(i as f64 * std::f64::consts::TAU / 4_000.0);
        [x, z].map(|c| (c * 10_000.0).round() as i32)
    };
    let fine = |v: i32| Fx::ratio(v, 10_000);
    let (mut tops, mut rows) = (Vec::new(), Vec::new());
    for r in 0..ROWS {
        let [x, z] = row_at(r);
        tops.push(Vec3Fx::new(fine(x), Fx::ONE, fine(z)));
        // Square to the rim.
        let out = Vec3Fx::new(fine(x) * Fx::ratio(1, 8), Fx::ZERO, fine(z));
        rows.push(cloth_kit::row(r as u16, LINKS as u16, out));
    }
    let sheet = ClothSheet3d {
        rows,
        closed: true,
        feel: touchy(),
    };
    (cloth_kit::rows_from(&tops, LINKS as u16), sheet)
}

/// How many times a bar goes through a way of a closed ring while it goes a unit out through the front at this speed, and
/// how many rows it leaves behind. Without `keys` the bar is a new one in every tick, so it is never swept.
fn pushed_through(speed: i32, keys: bool) -> (usize, usize) {
    let given = shroud();
    let cloth = made(&given, &[]);
    let mut state = ClothState3d::new();
    let bar = |z: Fx| [-1, 1].map(|x| Vec3Fx::new(Fx::ratio(9 * x, 10), Fx::ratio(-3, 20), z));
    let real = |z: Fx| bar(z).map(units);
    let mut z = Fx::ratio(1, 10);
    let mut through = 0;
    for t in 0..180 {
        if z >= Fx::ratio(11, 10) {
            break;
        }
        // It waits for a second.
        let was = z;
        if t >= 60 {
            z += Fx::ratio(speed, 60);
        }
        let key = if keys { 1 } else { t };
        let before = (t > 0).then(|| places(&state));
        let bars = [capsule(key, bar(z), Fx::ratio(3, 40))];
        step(&cloth, &given.0, &mut state, still(), &bars);
        let now = places(&state);
        let Some(before) = before else { continue };
        let (from, to) = (real(was), real(z));
        for r in 0..ROWS {
            for k in 0..LINKS {
                let (a, next) = (r * (LINKS + 1) + k, (r + 1) % ROWS * (LINKS + 1) + k);
                for [a, b] in [[a, a + 1], [a + 1, next + 1]] {
                    // The state only has the ends of ticks. In between, everything goes evenly in four small steps.
                    for n in 0..4 {
                        let part = |v: P, w: P, i: i32| on(v, w, f64::from(n + i) / 4.0);
                        let way = [0, 1]
                            .map(|i| [part(before[a], now[a], i), part(before[b], now[b], i)]);
                        let line = [0, 1].map(|i| [0, 1].map(|e| part(from[e], to[e], i)));
                        through += usize::from(pass(way, line));
                    }
                }
            }
        }
    }
    // Rows of the front that pass the height of the bar on the side of the body.
    let now = places(&state);
    let height = units(bar(z)[0]);
    let behind = (0..ROWS).filter(|r| {
        let row = &now[r * (LINKS + 1)..][..=LINKS];
        row.windows(2).any(|w| {
            let share = (w[0][1] - height[1]) / (w[0][1] - w[1][1]);
            let p = on(w[0], w[1], share);
            (0.0..=1.0).contains(&share) && p[0].abs() < 0.6 && p[2] > 0.0 && p[2] < height[2]
        })
    });
    (through, behind.count())
}

#[test]
fn a_ring_is_carried_by_a_bar_of_up_to_36_units_a_second() {
    for speed in [6, 24, 36] {
        assert_eq!(pushed_through(speed, true), (0, 0), "{speed}");
    }
    // A bar that is not swept does go through at that speed, so there is something to see.
    let (through, behind) = pushed_through(36, false);
    assert!(through > 0 && behind > 0, "{through} {behind}");
}

/// How far from `a` along `ab` and from `c` along `cd` the two are nearest, as shares.
fn nearest([a, b]: [P; 2], [c, d]: [P; 2]) -> [f64; 2] {
    let (u, v) = (less(b, a), less(d, c));
    let to = |p: P, from: P, way: P| {
        (dot(less(p, from), way) / dot(way, way).max(1e-12)).clamp(0.0, 1.0)
    };
    let far = |s: f64| {
        let t = to(on(a, b, s), c, v);
        apart(on(a, b, s), on(c, d, t))
    };
    // How far apart they are has one lowest place on the way.
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..100 {
        let (p, q) = (low + (high - low) / 3.0, high - (high - low) / 3.0);
        if far(p) < far(q) {
            high = q;
        } else {
            low = p;
        }
    }
    let t = to(on(a, b, low), c, v);
    [to(on(c, d, t), a, u), t]
}

/// The small steps of CLO-11 and the rules of CLO-18 in floats, for a ribbon of two bones that only feels what it touches.
fn by_the_contract(at: &mut [P; 3], bar: [[P; 2]; 2], reach: f64, long: f64) -> bool {
    let (mut speed, mut touched) = ([[0.0; 3]; 3], false);
    for n in 1..=4 {
        let place = |i: i32| [0, 1].map(|e| on(bar[0][e], bar[1][e], f64::from(n + i) / 4.0));
        let was = *at;
        for i in 1..3 {
            at[i] = [0, 1, 2].map(|c| at[i][c] + speed[i][c]);
        }
        for (a, b, part) in [(0, 1, [0.0, 1.0]), (1, 2, [0.5, 0.5])] {
            let way = less(at[b], at[a]);
            let far = dot(way, way).sqrt();
            let by = way.map(|c| c * (far - long) / far);
            at[a] = [0, 1, 2].map(|c| at[a][c] + by[c] * part[0]);
            at[b] = [0, 1, 2].map(|c| at[b][c] - by[c] * part[1]);
        }
        for (a, b) in [(0, 1), (1, 2)] {
            let (now, before) = (place(0), place(-1));
            let [_, pin] = nearest([at[0], at[0]], now);
            if apart(at[0], on(now[0], now[1], pin)) < reach {
                // A pin inside has a rule of its own (CLO-20), which is not tried here.
                return false;
            }
            let [s, t] = nearest([at[a], at[b]], now);
            let g = less(on(at[a], at[b], s), on(now[0], now[1], t));
            let f = less(on(was[a], was[b], s), on(before[0], before[1], t));
            let (far, crossed) = (dot(g, g).sqrt(), dot(g, f) < 0.0);
            if far >= 2.0 * reach || !crossed && far >= reach {
                continue;
            }
            touched = true;
            let deep = if crossed { -reach - far } else { reach - far };
            let shares = [if a == 0 { 0.0 } else { 1.0 - s }, s];
            let under = (shares[0].powi(2) + shares[1].powi(2)).max(0.25);
            for (i, share) in [(a, shares[0]), (b, shares[1])] {
                at[i] = [0, 1, 2].map(|c| at[i][c] + g[c] / far * deep * share / under);
            }
        }
        let most = 24.0 / 240.0;
        speed = [0, 1, 2].map(|i| {
            let way = less(at[i], was[i]);
            way.map(|c| c * (most / dot(way, way).sqrt().max(1e-9)).min(1.0))
        });
    }
    touched
}

#[test]
fn a_swept_collider_pushes_by_the_rules_of_the_contract() {
    // Bars from anywhere to anywhere near a ribbon, for one tick.
    let feel = ClothFeel3d {
        hertz: [Fx::ZERO; 2],
        gravity: Fx::ZERO,
        damping: Fx::ZERO,
        back: [Fx::from_int(32); 2],
        bend: fixed::Angle::HALF_TURN,
        ..touchy()
    };
    let given = curtain(1, 2, feel);
    let cloth = made(&given, &[]);
    let mut dice = 1_u32;
    let mut roll = |most: i32| {
        dice = dice.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (dice >> 8) as i32 % (2 * most + 1) - most
    };
    let (mut touched, mut off) = (0, 0);
    for _ in 0..600 {
        let mut near = || vec(roll(60), 70 + roll(60), roll(60));
        let ends = [near(), near()];
        let by = vec(roll(40), roll(40), roll(40));
        let bars = [ends, ends.map(|e| e.add(by))].map(|e| capsule(1, e, Fx::ratio(1, 20)));
        let mut state = ClothState3d::new();
        // The bar gets its place without touching: the sheet is where the pose has it after a first tick far from it.
        step(&cloth, &given.0, &mut state, still(), &[]);
        let mut saved = serde_json::to_value(&state).unwrap();
        let raw = ends.map(|e| [e.x.0, e.y.0, e.z.0]);
        saved["world"] = serde_json::json!([{"key": 1, "ends": raw}]);
        let mut state: ClothState3d = serde_json::from_value(saved).unwrap();
        let mut at: [P; 3] = places(&state).try_into().unwrap();
        step(&cloth, &given.0, &mut state, still(), &bars[1..]);
        let real = [ends, ends.map(|e| e.add(by))].map(|e| e.map(units));
        let reach = f64::from(Fx::ratio(1, 20).0 + Fx::ratio(1, 10).0) / 65_536.0;
        if by_the_contract(
            &mut at,
            real,
            reach,
            f64::from(Fx::ratio(30, 100).0) / 65_536.0,
        ) {
            touched += 1;
            let far = places(&state).into_iter().zip(at).map(|(a, b)| apart(a, b));
            off += usize::from(far.fold(0.0, f64::max) > 1e-3);
        }
    }
    // Where two ways out are as near a rounding decides, which is rare.
    assert!(touched > 100, "{touched}");
    assert!(off * 100 <= touched, "{off} of {touched}");
}

#[test]
fn a_shot_does_not_change_how_an_arm_is_swept() {
    let given = ring(16, 5, touchy());
    // The arm is a bar on the rig's own spare bone.
    let arm = |z: i32| {
        let ends = [vec(-20, 20, z), vec(20, 20, z)];
        SpringCollider3d::capsule(SPARE, ends[0], ends[1], Fx::ratio(3, 40))
    };
    let cloth = made(&given, &[arm(0)]);
    let run = |shot: Option<ClothCollider3d>, from: usize| {
        let mut state = ClothState3d::new();
        let mut all = Vec::new();
        for t in 0..90 {
            let mut pose = given.0.setup_pose_eval();
            pose.local[1].pos = vec(0, 0, 10 + 40 * (t as i32 - 60).clamp(0, 3));
            let there = shot.filter(|_| t >= from);
            let world = ClothWorld3d {
                colliders: there.as_slice(),
                ..ClothWorld3d::default()
            };
            cloth.step(&mut state, still(), &mut pose, world);
            all.push(saved_points(&state));
        }
        all
    };
    let alone = run(None, 0);
    // The front is carried out.
    let front = alone[63].iter().map(|p| p[2]).max().unwrap();
    assert!(front > 1 << 24, "{front}");
    // A shot far below that appears in the tick in which the arm starts.
    let ends = [vec(0, -500, 0), vec(0, -500, 0)];
    assert_eq!(run(Some(capsule(7, ends, Fx::ONE)), 61), alone);
}

#[test]
fn one_sword_goes_and_another_comes_in_the_same_tick() {
    let given = curtain(6, 4, touchy());
    let cloth = made(&given, &[]);
    let sword =
        |key: u64, z: i32| capsule(key, [vec(-50, 40, z), vec(150, 40, z)], Fx::ratio(1, 20));
    // The curtain hangs at 0 and a sword is on each side of it, out of reach.
    let run = |second: ClothCollider3d| {
        let mut state = ClothState3d::new();
        for _ in 0..30 {
            step(&cloth, &given.0, &mut state, still(), &[sword(1, 40)]);
        }
        step(&cloth, &given.0, &mut state, still(), &[second]);
        state
    };
    let free = {
        let mut state = ClothState3d::new();
        (0..31).for_each(|_| step(&cloth, &given.0, &mut state, still(), &[]));
        saved_points(&state)
    };
    // Another sword on the other side did not come through the cloth. The same one did.
    assert_eq!(saved_points(&run(sword(2, -40))), free);
    assert_ne!(saved_points(&run(sword(1, -40))), free);
    // The new one is swept from its second tick on.
    let mut state = run(sword(2, -40));
    step(&cloth, &given.0, &mut state, still(), &[sword(2, 40)]);
    assert!(places(&state).iter().any(|p| p[2] > 0.2));
}

#[test]
fn the_order_of_the_list_does_not_matter_to_a_sweep() {
    let given = ring(12, 4, touchy());
    let cloth = made(&given, &[]);
    let run = |order: [usize; 3]| {
        let mut state = ClothState3d::new();
        for t in 0..60 {
            let z = 10 + 5 * t.min(20);
            let all = [
                capsule(9, [vec(-10, 30, z), vec(10, 30, z)], Fx::ratio(1, 20)),
                capsule(4, [vec(z, 0, -10), vec(z, 0, 10)], Fx::ratio(1, 20)),
                capsule(1 << 40, [vec(-z, 20, 0); 2], Fx::ratio(1, 10)),
            ];
            // It changes from tick to tick, too.
            let order = order.map(|i| all[(i + t as usize * order[0]) % 3]);
            step(&cloth, &given.0, &mut state, still(), &order);
        }
        state
    };
    let state = run([0, 1, 2]);
    assert_eq!(run([2, 1, 0]), state);
    assert_eq!(hash(&run([1, 0, 2])), hash(&state));
}

#[test]
fn what_leaps_more_than_8_units_is_not_swept() {
    let feel = ClothFeel3d {
        drag: Fx::ONE,
        ..touchy()
    };
    let given = curtain(4, 3, feel);
    let cloth = made(&given, &[]);
    let post = |z: i32| capsule(1, [vec(30, 100, z), vec(30, 0, z)], Fx::ratio(1, 10));
    let run = |colliders: [Option<ClothCollider3d>; 2]| {
        let mut state = ClothState3d::new();
        for c in &colliders {
            step(&cloth, &given.0, &mut state, still(), c.as_slice());
        }
        places(&state)
    };
    let free = run([None, None]);
    // The test sees no further than twice the reach, so the cloth is near the end of the leap.
    let reached = |from: i32| {
        let there = run([Some(post(from)), Some(post(-25))]);
        let far = there.iter().zip(&free).map(|(a, b)| apart(*a, *b));
        far.fold(0.0, f64::max) > 0.05
    };
    assert!(!reached(-600));
    assert!(reached(774));
    assert!(!reached(776));
}

#[test]
fn a_teleport_away_from_a_post_does_not_draw_it_through_the_cloth() {
    let given = ring(10, 4, touchy());
    let own = SpringCollider3d::capsule(SPARE, vec(0, 90, 0), vec(0, 0, 0), Fx::ratio(1, 5));
    let cloth = made(&given, &[own]);
    let post = [capsule(
        3,
        [vec(0, 200, 120), vec(0, -200, 120)],
        Fx::ratio(2, 5),
    )];
    let mut state = ClothState3d::new();
    for _ in 0..30 {
        step(&cloth, &given.0, &mut state, still(), &post);
    }
    let there = at(vec(0, 0, 250), 0);
    let mut put = state.clone();
    put.teleport(there);
    // The post is behind the character now, and the cloth hangs as if it had always been there.
    let mut without = state.clone();
    without.teleport(there);
    for _ in 0..5 {
        step(&cloth, &given.0, &mut put, there, &post);
        step(&cloth, &given.0, &mut without, there, &[]);
        assert_eq!(saved_points(&put), saved_points(&without));
    }
    // With the old place of the post it is drawn through.
    let mut kept = state.clone();
    kept.teleport(there);
    let mut saved = serde_json::to_value(&kept).unwrap();
    assert_eq!(saved["world"], serde_json::json!([]));
    saved["world"] = serde_json::to_value(&state).unwrap()["world"].clone();
    let mut kept: ClothState3d = serde_json::from_value(saved).unwrap();
    state.teleport(there);
    step(&cloth, &given.0, &mut kept, there, &post);
    step(&cloth, &given.0, &mut state, there, &post);
    let ways = places(&kept).into_iter().zip(places(&state));
    assert!(ways.map(|(a, b)| apart(a, b)).fold(0.0, f64::max) > 0.05);
}

#[test]
fn a_reset_sweeps_nothing_in_its_first_tick() {
    let given = curtain(4, 3, touchy());
    let cloth = made(
        &given,
        &[SpringCollider3d::sphere(
            SPARE,
            vec(20, 40, 0),
            Fx::ratio(1, 10),
        )],
    );
    let run = |reset: bool| {
        let mut state = ClothState3d::new();
        let mut pose = given.0.setup_pose_eval();
        let bar = |z: i32| {
            [capsule(
                1,
                [vec(0, 80, z), vec(60, 80, z)],
                Fx::ratio(1, 20),
            )]
        };
        let mut tick = |state: &mut ClothState3d, z: i32| {
            pose.local[1].pos = vec(0, 0, z);
            let world = ClothWorld3d {
                colliders: &bar(z),
                ..ClothWorld3d::default()
            };
            cloth.step(state, still(), &mut pose.clone(), world);
        };
        tick(&mut state, -40);
        if reset {
            state.reset();
        }
        tick(&mut state, 40);
        saved_points(&state)
    };
    let mut pose = given.0.setup_pose_eval();
    pose.local[1].pos = vec(0, 0, 40);
    let mut fresh = ClothState3d::new();
    cloth.step(&mut fresh, still(), &mut pose, ClothWorld3d::default());
    assert_eq!(run(true), saved_points(&fresh));
    assert_ne!(run(false), run(true));
}

#[test]
fn a_post_is_swept_by_as_much_of_a_walk_as_the_cloth_feels() {
    // The character walks through a post in one tick. A cloth without drag is taken along by all of the way, so the post
    // passes it. One that feels everything stays where it was, in front of the post.
    let passed = |drag: Fx| {
        let feel = ClothFeel3d { drag, ..touchy() };
        let given = curtain(4, 3, feel);
        let cloth = made(&given, &[]);
        let post = [capsule(
            1,
            [vec(30, 5, 25), vec(30, -40, 25)],
            Fx::ratio(1, 20),
        )];
        let (mut with, mut free) = (ClothState3d::new(), ClothState3d::new());
        for root in [still(), at(vec(0, 0, 40), 0)] {
            step(&cloth, &given.0, &mut with, root, &post);
            step(&cloth, &given.0, &mut free, root, &[]);
        }
        let ways = places(&with).into_iter().zip(places(&free));
        ways.map(|(a, b)| apart(a, b)).fold(0.0, f64::max)
    };
    let [none, all] = [Fx::ZERO, Fx::ONE].map(passed);
    assert!(none > 0.1 && all < 0.02, "{none} {all}");
}

#[test]
fn a_cloth_at_rest_wakes_when_a_collider_that_touches_it_moves() {
    let given = curtain(4, 3, touchy());
    let cloth = made(&given, &[]);
    let post = |z: Fx| {
        let ends = [vec(30, 80, 0), vec(30, 0, 0)].map(|p| Vec3Fx { z, ..p });
        capsule(1, ends, Fx::ratio(1, 10))
    };
    let far = |x: i32| capsule(2, [vec(x, 0, 500); 2], Fx::ONE);
    let mut state = ClothState3d::new();
    for t in 0..2_000 {
        step(
            &cloth,
            &given.0,
            &mut state,
            still(),
            &[post(Fx::ratio(1, 8)), far(t)],
        );
    }
    let still_there = |s: &ClothState3d| saved_points(s).iter().all(|p| p[3..] == [0; 3]);
    // One that is nowhere near may move as it likes.
    assert!(still_there(&state));
    let near = Fx(Fx::ratio(1, 8).0 - 1);
    step(&cloth, &given.0, &mut state, still(), &[post(near), far(0)]);
    assert!(!still_there(&state));
}

#[test]
fn a_save_keeps_where_the_colliders_were() {
    let given = ring(12, 4, touchy());
    let own = SpringCollider3d::sphere(SPARE, vec(0, 30, 0), Fx::ratio(1, 10));
    let cloth = made(&given, &[own]);
    let mut state = ClothState3d::new();
    let mut other = ClothState3d::new();
    for t in 0..120 {
        let mut pose = given.0.setup_pose_eval();
        let swing = turned(Vec3Fx::Y, 7 * t).rotate(vec(60, 0, 0));
        pose.local[1].pos = swing;
        let sword = [
            capsule(
                u64::MAX,
                [vec(-60, 10, t - 50), vec(60, 0, t - 50)],
                Fx::ratio(1, 20),
            ),
            capsule(5, [swing.neg(), swing.neg()], Fx::ratio(1, 10)),
        ];
        let world = ClothWorld3d {
            colliders: &sword,
            ..ClothWorld3d::default()
        };
        cloth.step(&mut state, still(), &mut pose.clone(), world);
        if t == 50 {
            other = serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap();
        } else if t > 50 {
            cloth.step(&mut other, still(), &mut pose, world);
        }
        assert!(t < 50 || hash(&other) == hash(&state), "{t}");
    }
    let saved = serde_json::to_value(&state).unwrap();
    assert_eq!(saved["own"].as_array().unwrap().len(), 1);
    let keys: Vec<u64> = saved["world"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w["key"].as_u64().unwrap())
        .collect();
    assert_eq!(keys, [5, u64::MAX]);
}
