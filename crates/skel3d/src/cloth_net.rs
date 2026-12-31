//! The points of a sheet of cloth and what ties them, solved in small steps (cloth contract, CLO-9 to CLO-14 and CLO-34).
//!
//! Places have 24 digits after the point and speeds are ways in a small step. Products are rounded to the nearest, halves up.

use crate::cloth::Sheet;
use crate::cloth_contacts::{Body, Ends, Solid};
use crate::cloth_ties::{Tie, ties};
use crate::q30::{self, Dir};
use fixed::{Affine3, Angle, Fx, QuatFx, isqrt_u64};

pub(crate) type V = [i64; 3];
pub(crate) const UNIT: i64 = 1 << 24;
/// How many small steps a tick has.
pub(crate) const STEPS: i64 = 4;
/// No point is further than this from the root on an axis, and nothing adds more than this to a speed in a small step.
pub(crate) const EDGE: i64 = 32 * UNIT;
/// The most units that a point goes in a second.
const FASTEST: i64 = 24;
/// 2 pi with 44 digits.
const FULL_TURN: i128 = 110_534_964_875_444;

pub(crate) fn add(a: V, b: V) -> V {
    std::array::from_fn(|i| a[i] + b[i])
}

pub(crate) fn sub(a: V, b: V) -> V {
    std::array::from_fn(|i| a[i] - b[i])
}

pub(crate) fn dot(a: V, b: V) -> i64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// `v` times `by`, which has this many digits.
pub(crate) fn times(v: V, by: i64, digits: u32) -> V {
    v.map(|c| (c * by + (1 << (digits - 1))) >> digits)
}

/// Brings a place into the box that a cloth stays in.
pub(crate) fn inside(v: V) -> V {
    v.map(|c| c.clamp(-EDGE, EDGE))
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Knot {
    /// Goes where the pose has it.
    pin: bool,
    /// The share of the way to its goal that a small step covers, with 30 digits.
    pull: i64,
    /// How far it gets behind its goal.
    back: i64,
    /// The sine and the cosine, with 30 digits, of how far the bone that ends here swings from where the pose has it, if there is
    /// a bound to that.
    swing: Option<[i64; 2]>,
}

/// A sheet as the solver sees it. Its points are numbered row by row, each from its pin down.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Net {
    knots: Vec<Knot>,
    ties: Vec<Tie>,
    /// Two points each. What is between them is kept out of colliders.
    ways: Vec<[usize; 2]>,
    thickness: Fx,
    groups: u32,
    /// The share of its speed that a point keeps in a small step, with 30 digits.
    keep: i64,
    /// Small steps in a second.
    rate: i64,
    /// The furthest that a point of a sheet at rest would go in a tick, on any axis.
    still: i64,
}

/// Where the points of one sheet are during a tick. Kept from tick to tick so that a step need not allocate.
#[derive(Clone, Default)]
pub(crate) struct Threads {
    pub at: Vec<V>,
    pub speed: Vec<V>,
    /// Where the pose has them.
    pub goal: Vec<V>,
    /// Which way the bone that ends at each runs in the pose, if there is a bound to its swing.
    along: Vec<Dir>,
    /// Away from the body, for each as the pose has its bone. A pin has none.
    pub out: Vec<Dir>,
    /// What each gains in speed in a small step.
    pub push: Vec<V>,
    /// Where they were before the tick.
    from: Vec<V>,
    /// Where bones are that something hangs on, by their numbers, as far as this tick has found out.
    pub placed: Vec<Option<(Affine3, QuatFx)>>,
    /// What each row hangs on.
    pub above: Vec<(Affine3, QuatFx)>,
    /// Where they were before the small step.
    pub was: Vec<V>,
    /// Which of the world's colliders count, by their keys.
    pub found: Vec<(u64, usize)>,
    /// All colliders of this tick, those near this sheet, and a bit for each of these and each way that could meet, in so many
    /// words for a way.
    pub bodies: Vec<Body>,
    pub solids: Vec<Solid>,
    /// The thickness, groups and drag that the solids are for.
    pub made_for: Option<(Fx, u32, Fx)>,
    pub pairs: Vec<u64>,
    pub words: usize,
    /// Whether one that could meet a way moved.
    pub stirred: bool,
}

/// Only how much room there is: what is in it says nothing about the state.
impl std::fmt::Debug for Threads {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let points = [
            &self.at,
            &self.speed,
            &self.goal,
            &self.push,
            &self.from,
            &self.was,
        ];
        let rest = [
            self.along.capacity(),
            self.out.capacity(),
            self.placed.capacity(),
            self.above.capacity(),
            self.found.capacity(),
            self.bodies.capacity(),
            self.solids.capacity(),
            self.pairs.capacity(),
        ];
        let all = points.into_iter().map(Vec::capacity).chain(rest);
        f.debug_list().entries(all).finish()
    }
}

/// `s / (1 + s)` with 30 digits, `s` being the square of the angle that this many swings a second go through in a small step.
fn pull(hertz: i64, rate: i64) -> i64 {
    let angle = (i128::from(hertz) * FULL_TURN / i128::from(rate)) >> 28;
    let square = angle * angle;
    ((square << 30) / ((1 << 64) + square)) as i64
}

/// `(60 / tick_rate)^2 / 20,000` of a unit to the nearest, at least the smallest there is.
fn resting(tick_rate: i64) -> i64 {
    let per = 20_000 * tick_rate * tick_rate;
    ((3600 * UNIT + per / 2) / per).max(1)
}

impl Net {
    /// `tick_rate` and the settings are in their ranges, and each row has one place at rest more than it has bones.
    pub(crate) fn new(sheet: &Sheet, tick_rate: u32) -> Self {
        let (rate, feel) = (i64::from(tick_rate) * STEPS, &sheet.feel);
        let (sin, cos) = feel.swing.sin_cos();
        let swing = [sin, cos].map(|v| i64::from(v.0) << 14);
        let bound = Some(swing).filter(|_| feel.swing < Angle::HALF_TURN);
        let mut knots = Vec::new();
        for row in &sheet.rows {
            let links = row.given.bones.len();
            let [top, hem] = feel.hertz.map(|v| i64::from(v.0));
            knots.extend((0..=links).map(|k| {
                let down = k.saturating_sub(1) as i64;
                let hertz = top + (hem - top) * down / (links as i64 - 1).max(1);
                let [back, more] = feel.back.map(|v| i64::from(v.0) << 8);
                Knot {
                    pin: k == 0,
                    pull: pull(hertz, rate),
                    back: back + k as i64 * more,
                    swing: bound.filter(|_| k > 0),
                }
            }));
        }
        let (ties, ways) = ties(sheet);
        let lost = (i64::from(feel.damping.0) << 14) / rate;
        Self {
            knots,
            ties,
            ways,
            thickness: feel.radius,
            groups: feel.groups,
            keep: (q30::ONE - lost).max(0),
            rate,
            still: resting(i64::from(tick_rate)),
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.knots.len()
    }

    /// What pushes a point in a small step. `push` is in units per second squared, with 32 digits.
    pub(crate) fn pushed(&self, push: V) -> V {
        let small = (self.rate * self.rate) << 8;
        push.map(|c| ((c + small / 2).div_euclid(small)).clamp(-EDGE, EDGE))
    }

    /// Brings a speed under the bound.
    pub(crate) fn slowed(&self, speed: V) -> V {
        let most = FASTEST * UNIT / self.rate;
        let square = dot(speed, speed);
        if square <= most * most {
            return speed;
        }
        let fast = i64::from(isqrt_u64(square as u64)) + 1;
        speed.map(|c| c * most / fast)
    }

    /// Finds what could push the sheet in this tick. `carried` takes places of the last tick along with the character,
    /// by as much as the `drag` of the sheet says.
    pub(crate) fn meet(&self, t: &mut Threads, drag: Fx, carried: impl Fn(Ends) -> Ends) {
        t.meet(&self.ways, self.thickness, self.groups, drag, carried);
    }

    /// One tick. If the character has not `moved` and nothing that could push the sheet has, and it hardly would, it is left as
    /// it was and at rest.
    pub(crate) fn solve(&self, t: &mut Threads, moved: bool) {
        t.from.clone_from(&t.at);
        t.along.clear();
        let runs = |(i, knot): (usize, &Knot)| {
            knot.swing?;
            q30::unit(sub(t.goal[i], t.goal[i - 1]))
        };
        let knots = self.knots.iter().enumerate();
        t.along.extend(knots.map(|k| runs(k).unwrap_or_default()));
        for left in (1..=STEPS).rev() {
            let near = t.solids.iter_mut().filter(|s| s.near);
            near.for_each(|s| s.go(STEPS + 1 - left));
            t.was.clone_from(&t.at);
            for (i, knot) in self.knots.iter().enumerate() {
                if knot.pin {
                    t.at[i] = add(t.at[i], sub(t.goal[i], t.at[i]).map(|c| c / left));
                    continue;
                }
                // Rounded toward 0, or a slow point in a short step would never lose any speed.
                let kept = t.speed[i].map(|c| c * self.keep / q30::ONE);
                let next = inside(add(t.at[i], add(kept, t.push[i])));
                t.at[i] = inside(add(next, times(sub(t.goal[i], next), knot.pull, 30)));
            }
            for tie in &self.ties {
                let pins = tie.ends.map(|i| self.knots[i].pin);
                tie.hold(pins, &mut t.at);
            }
            self.swing_back(t);
            for (i, knot) in self.knots.iter().enumerate() {
                let out = t.out[i].map(i64::from);
                let behind = -knot.back - (dot(sub(t.at[i], t.goal[i]), out) >> 30);
                if !knot.pin && behind > 0 {
                    t.at[i] = inside(add(t.at[i], times(out, behind, 30)));
                }
            }
            t.push_out(&self.ways, |i| self.knots[i].pin);
            for (i, speed) in t.speed.iter_mut().enumerate() {
                *speed = self.slowed(sub(t.at[i], t.was[i]));
            }
        }
        if !moved && !t.stirred && self.at_rest(t) {
            t.at.clone_from(&t.from);
            t.speed.fill([0; 3]);
        }
    }

    /// Takes the end of each bone that has swung too far a quarter of the way back to the nearest place where it has not, from
    /// the top of a row down.
    fn swing_back(&self, t: &mut Threads) {
        for (i, knot) in self.knots.iter().enumerate() {
            let Some([sin, cos]) = knot.swing.filter(|_| t.along[i] != [0; 3]) else {
                continue;
            };
            let along = t.along[i].map(i64::from);
            let way = sub(t.at[i], t.at[i - 1]);
            let far = dot(way, along) >> 30;
            if cos <= 0 && far >= 0 {
                continue;
            }
            let long = i64::from(isqrt_u64(dot(way, way) as u64));
            let least = (long * cos) >> 30;
            if far >= least {
                continue;
            }
            let beside = |v: V| sub(v, times(along, dot(v, along) >> 30, 30));
            let mut side = beside(way);
            // Straight against the pose there is no nearest place, so it comes back on the outside.
            let slight = long / 64;
            if far < 0 && dot(side, side) < slight * slight {
                side = beside(t.out[i].map(i64::from));
            }
            let side = q30::unit(side).unwrap_or_else(|| q30::square_to(t.along[i]));
            let across = times(side.map(i64::from), (long * sin) >> 30, 30);
            let back = sub(add(times(along, least, 30), across), way);
            t.at[i] = inside(add(t.at[i], back.map(|c| c / 4)));
        }
    }

    fn at_rest(&self, t: &Threads) -> bool {
        let near = |i: usize| {
            sub(t.at[i], t.from[i])
                .iter()
                .all(|c| c.abs() <= self.still)
        };
        let stays = |(i, knot): (usize, &Knot)| match knot.pin {
            true => t.goal[i] == t.from[i],
            false => near(i),
        };
        self.knots.iter().enumerate().all(stays)
    }
}
