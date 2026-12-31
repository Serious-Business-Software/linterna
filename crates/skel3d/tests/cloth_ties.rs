//! What keeps the points of a sheet together, and in which order (cloth contract, CLO-9, CLO-11, CLO-12 and CLO-14).

mod cloth_kit;

use cloth_kit::{
    LINK, apart, curtain, id, places, ring, row, rows_from, still, turned, units, vec,
};
use fixed::{Angle, Fx, Vec3Fx};
use skel3d::{
    ClothFeel3d, ClothRig3d, ClothSheet3d, ClothState3d, ClothWorld3d, Pose3dEval, SkeletonData3d,
};

type P = [f64; 3];

fn real(v: Fx) -> f64 {
    f64::from(v.0) / 65_536.0
}

/// The cloth of a sheet, its state, and the pose that it follows.
struct Run {
    cloth: ClothRig3d,
    state: ClothState3d,
    pose: Pose3dEval,
}

impl Run {
    fn new(rig: &SkeletonData3d, sheet: &ClothSheet3d, rate: u32) -> Self {
        let mut run = Self {
            cloth: ClothRig3d::new(rig, rate, vec![sheet.clone()]).unwrap(),
            state: ClothState3d::new(),
            pose: rig.setup_pose_eval(),
        };
        run.tick();
        run
    }

    fn tick(&mut self) {
        let world = ClothWorld3d::default();
        self.cloth
            .step(&mut self.state, still(), &mut self.pose.clone(), world);
    }

    fn goals(&self, sheet: &ClothSheet3d) -> Vec<P> {
        let row = |r: &skel3d::ClothRow3d| {
            let last = r.bones[r.bones.len() - 1];
            let tail = self.pose.world_rot(last).rotate(r.tail);
            let end = self.pose.world_pos(last).add(tail);
            let mut all: Vec<P> = r
                .bones
                .iter()
                .map(|b| units(self.pose.world_pos(*b)))
                .collect();
            all.push(units(end));
            all
        };
        sheet.rows.iter().flat_map(row).collect()
    }
}

/// The listing of CLO-11 without colliders, in floats and by itself.
struct Listing {
    rate: f64,
    feel: ClothFeel3d,
    rest: Vec<P>,
    rows: Vec<Vec<usize>>,
    closed: bool,
    at: Vec<P>,
    speed: Vec<P>,
    /// Takes the rows from the last to the first where the contract takes them from the first on.
    backward: bool,
}

fn less(a: P, b: P) -> P {
    [0, 1, 2].map(|i| a[i] - b[i])
}

impl Listing {
    fn new(sheet: &ClothSheet3d, rest: Vec<P>, rate: u32) -> Self {
        let mut from = 0;
        let mut row = |bones: usize| {
            from += bones + 1;
            (from - bones - 1..from).collect()
        };
        Self {
            rate: f64::from(rate) * 4.0,
            feel: sheet.feel,
            rows: sheet.rows.iter().map(|r| row(r.bones.len())).collect(),
            closed: sheet.closed,
            at: rest.clone(),
            speed: vec![[0.0; 3]; rest.len()],
            rest,
            backward: false,
        }
    }

    fn is_pin(&self, i: usize) -> bool {
        self.rows.iter().any(|r| r[0] == i)
    }

    fn tie(&mut self, a: usize, b: usize, least: f64, most: f64) {
        let way = less(self.at[b], self.at[a]);
        let long = apart(self.at[a], self.at[b]);
        let past = long - long.clamp(least, most);
        let (wa, wb) = match (self.is_pin(a), self.is_pin(b)) {
            (true, true) => (0.0, 0.0),
            (true, false) => (0.0, 1.0),
            (false, true) => (1.0, 0.0),
            (false, false) => (0.5, 0.5),
        };
        for (i, way) in way.iter().enumerate() {
            self.at[a][i] += way / long * past * wa;
            self.at[b][i] -= way / long * past * wb;
        }
    }

    fn at_rest(&self, a: usize, b: usize) -> f64 {
        apart(self.rest[a], self.rest[b])
    }

    /// The least distance of the ends of two bones.
    fn bent(&self, a: usize, m: usize, b: usize) -> f64 {
        let (u, v) = (
            less(self.rest[m], self.rest[a]),
            less(self.rest[b], self.rest[m]),
        );
        let (l, k) = (self.at_rest(a, m), self.at_rest(m, b));
        let cos = (0..3).map(|i| u[i] * v[i]).sum::<f64>() / l / k;
        let more = f64::from(self.feel.bend.0) / f64::from(u32::MAX) * std::f64::consts::TAU;
        let turn = (cos.clamp(-1.0, 1.0).acos() + more).min(std::f64::consts::PI);
        (l * l + k * k + 2.0 * l * k * turn.cos()).sqrt()
    }

    fn ties(&mut self) {
        let f = self.feel;
        let deepest = self.rows.iter().map(|r| r.len() - 1).max().unwrap();
        let count = self.rows.len();
        let mut order: Vec<usize> = (0..count).collect();
        let mut pairs: Vec<usize> = (0..if self.closed { count } else { count - 1 }).collect();
        if self.backward {
            order.reverse();
            pairs.reverse();
        }
        for k in 0..deepest {
            for &r in &order {
                if let Some(&[a, b]) = self.rows[r].get(k..k + 2).and_then(|w| w.first_chunk()) {
                    let long = self.at_rest(a, b);
                    self.tie(a, b, long, long);
                }
            }
            for &r in &pairs {
                let (p, q) = (self.rows[r].clone(), self.rows[(r + 1) % count].clone());
                if p.len().min(q.len()) > k + 1 {
                    let across = self.at_rest(p[k + 1], q[k + 1]);
                    self.tie(
                        p[k + 1],
                        q[k + 1],
                        across * real(f.fold),
                        across * real(f.give),
                    );
                    for (a, b) in [(p[k], q[k + 1]), (q[k], p[k + 1])] {
                        self.tie(a, b, 0.0, self.at_rest(a, b) * real(f.shear));
                    }
                }
            }
        }
        for k in 1..deepest {
            for &r in &order {
                let row = self.rows[r].clone();
                if row.len() > k + 1 {
                    let least = self.bent(row[k - 1], row[k], row[k + 1]);
                    self.tie(row[k - 1], row[k + 1], least, f64::INFINITY);
                }
            }
        }
    }

    fn tick(&mut self, goals: &[P]) {
        let from = self.at.clone();
        let [top, hem] = self.feel.hertz.map(real);
        for n in 1..=4 {
            let was = self.at.clone();
            for row in self.rows.clone() {
                for (k, &i) in row.iter().enumerate() {
                    if k == 0 {
                        let part = f64::from(n) / 4.0;
                        self.at[i] =
                            [0, 1, 2].map(|c| from[i][c] + (goals[i][c] - from[i][c]) * part);
                        continue;
                    }
                    let down = if row.len() > 2 {
                        (k - 1) as f64 / (row.len() - 2) as f64
                    } else {
                        0.0
                    };
                    let turn = std::f64::consts::TAU * (top + (hem - top) * down) / self.rate;
                    let pull = turn * turn / (1.0 + turn * turn);
                    let keep = (1.0 - real(self.feel.damping) / self.rate).max(0.0);
                    let fall = real(self.feel.gravity) / self.rate / self.rate;
                    let push = [0.0, -fall, 0.0];
                    for (c, goal) in goals[i].iter().enumerate() {
                        self.speed[i][c] = self.speed[i][c] * keep + push[c];
                        self.at[i][c] += self.speed[i][c];
                        self.at[i][c] += (goal - self.at[i][c]) * pull;
                    }
                }
            }
            self.ties();
            let most = 24.0 / self.rate;
            let speed = |(at, was): (&P, P)| {
                let way = less(*at, was);
                way.map(|c| c * (most / apart(way, [0.0; 3])).min(1.0))
            };
            self.speed = self.at.iter().zip(was).map(speed).collect();
        }
    }
}

/// The furthest that a point of the engine's cloth is from that of the listing, over a run that shakes the sheet.
fn off(rig: &SkeletonData3d, sheet: &ClothSheet3d, backward: bool) -> f64 {
    let mut sheet = sheet.clone();
    // Not in this listing.
    sheet.feel.back = [Fx::from_int(32); 2];
    sheet.feel.swing = Angle::HALF_TURN;
    let sheet = &sheet;
    let mut run = Run::new(rig, sheet, 60);
    let mut listing = Listing::new(sheet, run.goals(sheet), 60);
    listing.backward = backward;
    listing.tick(&run.goals(sheet));
    let mut most = 0.0;
    for t in 0..30_i32 {
        run.pose.local[0].rot = turned(vec(1, 2, 0), 6 * (t % 16 - 8).abs());
        run.pose.local[0].pos = vec(0, 0, 4 * (t % 14 - 7).abs());
        run.tick();
        listing.tick(&run.goals(sheet));
        for (a, b) in places(&run.state).iter().zip(&listing.at) {
            most = f64::max(most, apart(*a, *b));
        }
    }
    most
}

fn stiff() -> ClothFeel3d {
    ClothFeel3d {
        gravity: Fx::from_int(30),
        fold: Fx::ratio(9, 10),
        give: Fx::ONE,
        shear: Fx::ONE,
        bend: Angle::from_degrees(5),
        ..ClothFeel3d::cloak()
    }
}

#[test]
fn it_is_the_listing_of_the_contract() {
    for (label, (rig, mut sheet)) in [
        ("curtain", curtain(4, 4, stiff())),
        ("ring", ring(5, 4, stiff())),
        ("cloak", ring(7, 3, ClothFeel3d::cloak())),
    ] {
        let near = off(&rig, &sheet, false);
        assert!(near < 2e-3, "{label}: {near}");
        // The order matters to this run, or it would prove nothing.
        let other = off(&rig, &sheet, true);
        assert!(other > 5.0 * near && other > 2e-3, "{label}: {other}");
        // Rows of different lengths are tied as deep as the shorter one goes.
        sheet.rows[1].bones.truncate(1);
        sheet.rows[2].bones.truncate(2);
        let near = off(&rig, &sheet, false);
        assert!(near < 2e-3, "{label}, uneven: {near}");
    }
}

#[test]
fn a_hanging_sheet_keeps_its_lengths() {
    for rate in [30, 60, 1_000] {
        let (rig, sheet) = ring(8, 5, ClothFeel3d::cloak());
        let mut run = Run::new(&rig, &sheet, rate);
        for _ in 0..rate.max(300) {
            run.tick();
        }
        let at = places(&run.state);
        for r in 0..8 {
            for k in 0..5 {
                let long = apart(at[r * 6 + k], at[r * 6 + k + 1]) * 100.0;
                assert!((long - f64::from(LINK)).abs() < 1.0, "{rate}: {long}");
            }
        }
    }
}

/// The widest gap between the hems of two neighbours after the animation pulled every other row to the side.
fn gap(together: bool) -> f64 {
    let feel = ClothFeel3d {
        hertz: [Fx::from_int(2); 2],
        ..ClothFeel3d::cloak()
    };
    let (rig, whole) = curtain(4, 4, feel);
    let sheets = if together {
        vec![whole]
    } else {
        let strip = |row: &skel3d::ClothRow3d| ClothSheet3d {
            rows: vec![row.clone()],
            ..whole.clone()
        };
        whole.rows.iter().map(strip).collect()
    };
    let cloth = ClothRig3d::new(&rig, 60, sheets).unwrap();
    let mut state = ClothState3d::new();
    let mut pose = rig.setup_pose_eval();
    let mut most = 0.0;
    for t in 0..200 {
        for r in [1, 3] {
            pose.local[usize::from(id(r, 0, 4).0)].rot = turned(Vec3Fx::Z, 50.min(t * 2));
        }
        cloth.step(
            &mut state,
            still(),
            &mut pose.clone(),
            ClothWorld3d::default(),
        );
        let at = places(&state);
        most = (0..3).fold(most, |m: f64, r| m.max(apart(at[r * 5 + 4], at[r * 5 + 9])));
    }
    most
}

#[test]
fn neighbours_stay_together_where_loose_rows_do_not() {
    let (tied, loose) = (gap(true), gap(false));
    assert!(tied < 0.24, "a fifth of a unit at rest: {tied}");
    assert!(loose > 0.6, "{loose}");
}

#[test]
fn a_joint_bends_no_more_than_it_may() {
    // The animation folds the lower half of a ribbon up.
    let turn = |bend: i32| {
        let feel = ClothFeel3d {
            gravity: Fx::ZERO,
            hertz: [Fx::from_int(2); 2],
            bend: Angle::from_degrees(bend),
            ..ClothFeel3d::cloak()
        };
        let (rig, sheet) = curtain(1, 2, feel);
        let mut run = Run::new(&rig, &sheet, 60);
        run.pose.local[3].rot = turned(Vec3Fx::Z, 120);
        for _ in 0..600 {
            run.tick();
        }
        let at = places(&run.state);
        let (u, v) = (less(at[1], at[0]), less(at[2], at[1]));
        let cos = (0..3).map(|i| u[i] * v[i]).sum::<f64>() / 0.09;
        cos.clamp(-1.0, 1.0).acos().to_degrees()
    };
    let [little, much, free] = [20, 60, 180].map(turn);
    assert!((15.0..24.0).contains(&little), "{little}");
    assert!((50.0..64.0).contains(&much), "{much}");
    assert!(free > 100.0, "{free}");
}

#[test]
fn a_joint_counts_from_its_angle_at_rest() {
    // A row that is bent by 60 degrees at rest stays so with a `bend` of 0.
    let feel = ClothFeel3d {
        gravity: Fx::ZERO,
        bend: Angle::ZERO,
        ..ClothFeel3d::cloak()
    };
    let mut bones = rows_from(&[Vec3Fx::ZERO], 2).bones().to_vec();
    bones[3].rest_rot = turned(Vec3Fx::X, 60);
    let rig = SkeletonData3d::new(bones).unwrap();
    let sheet = ClothSheet3d {
        rows: vec![row(0, 2, Vec3Fx::Z)],
        closed: false,
        feel,
    };
    let mut run = Run::new(&rig, &sheet, 60);
    let before = places(&run.state);
    for _ in 0..100 {
        run.tick();
    }
    for (a, b) in places(&run.state).iter().zip(before) {
        assert!(apart(*a, b) < 1e-4);
    }
}

#[test]
fn points_in_one_place_go_apart_along_x() {
    // A straight row is at least 2 links long from its first point to its third with a `bend` of 0, and the pose, which is
    // where the first tick starts, has the two in one place.
    let feel = ClothFeel3d {
        gravity: Fx::ZERO,
        hertz: [Fx::ZERO; 2],
        bend: Angle::ZERO,
        ..ClothFeel3d::cloak()
    };
    let (rig, sheet) = curtain(1, 3, feel);
    let cloth = ClothRig3d::new(&rig, 60, vec![sheet]).unwrap();
    let mut pose = rig.setup_pose_eval();
    pose.local[4].rot = turned(Vec3Fx::Z, 180);
    let mut state = ClothState3d::new();
    cloth.step(&mut state, still(), &mut pose, ClothWorld3d::default());
    let at = places(&state);
    // The first pair has the pin, and its lower end is pushed toward plus X.
    assert!(at[2][0] > 0.01, "{at:?}");
    for pair in at.windows(2) {
        let long = apart(pair[0], pair[1]);
        assert!(long.is_finite() && long < 1.0, "{at:?}");
    }
}

#[test]
fn no_point_goes_faster_than_24_units_a_second() {
    for rate in [10, 60, 400] {
        let feel = ClothFeel3d {
            gravity: Fx::from_int(200),
            hertz: [Fx::ZERO; 2],
            damping: Fx::ZERO,
            ..ClothFeel3d::cloak()
        };
        let (rig, sheet) = curtain(3, 3, feel);
        let mut run = Run::new(&rig, &sheet, rate);
        let mut most = 0.0;
        for t in 0..300 {
            run.pose.local[0].pos = vec(0, 1_500 * (t % 2), 0);
            run.tick();
            for p in cloth_kit::saved_points(&run.state) {
                let speed = [p[3], p[4], p[5]].map(|c| c as f64 / f64::from(1 << 24));
                most = f64::max(most, apart(speed, [0.0; 3]) * f64::from(rate) * 4.0);
            }
        }
        assert!(most > 20.0 && most <= 24.0, "{rate}: {most}");
    }
}
