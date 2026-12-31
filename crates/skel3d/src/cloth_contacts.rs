//! Colliders that push the ways between the points of a cloth (cloth contract, CLO-17 to CLO-20, CLO-31 and CLO-32).

use crate::cloth_net::{EDGE, STEPS, Threads, UNIT, V, add, dot, inside, sub, times};
use crate::q30::{self, Dir, ONE};
use fixed::{Fx, isqrt_u64};

/// The middles of the two ends of a collider in the space of the skeleton, with 16 digits.
pub(crate) type Ends = [[i32; 3]; 2];

/// A collider of this tick.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Body {
    pub ends: Ends,
    /// Where they were after the last tick, as the character saw them then. Nothing if it was not there.
    pub was: Option<Ends>,
    pub radius: Fx,
    pub groups: u32,
}

/// The part of a collider that is near enough to a sheet to push it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Solid {
    /// Whether it is elsewhere than after the last tick.
    moved: bool,
    /// How near the middle of a way may be to its middle line.
    reach: i64,
    /// Where its ends were after the last tick and are after this one, and before and after the small step.
    from: [V; 2],
    to: [V; 2],
    was: [V; 2],
    now: [V; 2],
    /// Which way it runs after the small step and how far. A sphere has none of it.
    axis: Dir,
    span: i64,
    /// Holds it, thickness and all, in both places.
    size: [V; 2],
    /// Whether a way of the sheet could touch it in this tick. If not it is left where it was.
    pub near: bool,
}

/// What moves further than this on an axis in a tick, with 16 digits, is not swept.
const LEAP: i64 = 8 << 16;

/// The first end and the way to the other one, with 16 digits.
fn line(ends: Ends) -> [V; 2] {
    let [start, end] = ends.map(|p| p.map(i64::from));
    [start, sub(end, start)]
}

/// The shares of the way from one end to the other, with 30 digits and rounded outward, between which a line is no further than
/// `most` from the root on any axis.
fn stretch(ends: Ends, most: i64) -> Option<[i64; 2]> {
    let [start, way] = line(ends);
    let (mut from, mut to) = (0, ONE);
    for (a, d) in start.into_iter().zip(way) {
        if d == 0 {
            if a.abs() > most {
                return None;
            }
            continue;
        }
        let a = a * d.signum();
        from = from.max(((-most - a) << 30).div_euclid(d.abs()));
        to = to.min(-((a - most) << 30).div_euclid(d.abs()));
    }
    (from <= to).then_some([from, to])
}

/// The places at these shares of a line, with 24 digits.
fn cut(ends: Ends, shares: [i64; 2]) -> [V; 2] {
    let [start, way] = line(ends);
    shares.map(|share| add(start.map(|c| c << 8), times(way, share, 22)))
}

/// `num / den` between 0 and 1, with 30 digits.
fn share(num: i64, den: i64) -> i64 {
    if num <= 0 || den <= 0 {
        return 0;
    }
    if num >= den {
        return ONE;
    }
    // So that the numerator, the smaller one, has room for 30 more digits.
    let spare = (31 - den.leading_zeros() as i32).max(0);
    ((num >> spare) << 30) / (den >> spare)
}

/// The place at a share, with 30 digits, of the way between two.
fn at([a, b]: [V; 2], share: i64) -> V {
    add(a, times(sub(b, a), share, 30))
}

impl Solid {
    /// Nothing if no part of it comes near a sheet of this `thickness`. `carried` says where the character's movement took a
    /// place of the last tick, as the sheet feels it.
    fn new(given: &Body, carried: impl Fn(Ends) -> Ends, thickness: Fx) -> Option<Self> {
        let leaps = |was: &Ends| {
            let ends = was.iter().flatten().zip(given.ends.iter().flatten());
            ends.into_iter()
                .any(|(a, b)| (i64::from(*a) - i64::from(*b)).abs() > LEAP)
        };
        let was = given.was.map(carried).filter(|was| !leaps(was));
        let was = was.unwrap_or(given.ends);
        let reach = i64::from(given.radius.0) + i64::from(thickness.0);
        let most = (EDGE >> 8) + reach;
        let shares = match [was, given.ends].map(|ends| stretch(ends, most)) {
            [Some(a), Some(b)] => [a[0].min(b[0]), a[1].max(b[1])],
            [a, b] => a.or(b)?,
        };
        let (from, to) = (cut(was, shares), cut(given.ends, shares));
        Some(Self {
            size: around(
                [from[0], from[1], to[0], to[1]],
                i64::from(given.radius.0) << 8,
            ),
            moved: given.was.is_some_and(|was| was != given.ends),
            reach: reach << 8,
            from,
            to,
            was: from,
            now: from,
            axis: [0; 3],
            span: 0,
            near: false,
        })
    }

    /// Takes it to its place after small step number `n`, from 1.
    pub(crate) fn go(&mut self, n: i64) {
        self.was = self.now;
        let part = |i: usize| sub(self.to[i], self.from[i]).map(|c| c * n / STEPS);
        self.now = [0, 1].map(|i| add(self.from[i], part(i)));
        let way = sub(self.now[1], self.now[0]);
        self.axis = q30::unit(way).unwrap_or_default();
        self.span = (dot(way, self.axis.map(i64::from)) >> 30).max(0);
    }

    /// How far along it `p` is, seen from its first end.
    fn along(&self, p: V) -> i64 {
        dot(sub(p, self.now[0]), self.axis.map(i64::from)) >> 30
    }

    /// The square of how far `p` is from its middle line.
    fn off(&self, p: V) -> i64 {
        let far = self.along(p).clamp(0, self.span);
        let gap = sub(p, at(self.now, share(far, self.span)));
        dot(gap, gap)
    }

    /// Which share of the way from `a` to `b` and which share of its own length are nearest to each other.
    fn nearest(&self, a: V, b: V) -> [i64; 2] {
        let axis = self.axis.map(i64::from);
        let way = sub(b, a);
        let beside = |v: V| sub(v, times(axis, dot(v, axis) >> 30, 30));
        let (off, across) = (beside(sub(a, self.now[0])), beside(way));
        let (steep, all) = (dot(across, across), dot(way, way));
        let mut on = if steep > all >> 20 {
            share(-dot(off, across), steep)
        } else {
            // As good as side by side: the middle of what lies beside it.
            let (start, end) = (self.along(a), self.along(b));
            let (rise, up) = ((end - start).abs(), (end - start).signum());
            let at = |c: i64| share((c - start) * up, rise);
            if rise == 0 {
                ONE / 2
            } else {
                (at(0) + at(self.span)) / 2
            }
        };
        let place = self.along(at([a, b], on));
        let far = place.clamp(0, self.span);
        let there = share(far, self.span);
        if place != far {
            let end = self.now[usize::from(far > 0)];
            on = share(dot(sub(end, a), way), all);
        }
        [on, there]
    }

    /// Which way the part of `v` leads that is square to `way` and to the middle line: along those two nothing gets out. Nothing
    /// if that part is under 2^-20 of a unit, which may be no more than what was rounded off.
    fn aside(&self, v: V, way: V) -> Option<Dir> {
        let along = q30::unit(way).unwrap_or_default();
        let both = q30::cross(along, self.axis);
        // Side by side, or a sphere, or a way without length: there is one line at most to be square to.
        let beside = both.iter().all(|c| c.abs() < ONE >> 15);
        let part = if beside {
            let line = if along == [0; 3] { self.axis } else { along };
            let line = line.map(i64::from);
            sub(v, times(line, dot(v, line) >> 30, 30))
        } else {
            let square = q30::unit(both)?.map(i64::from);
            times(square, dot(v, square) >> 30, 30)
        };
        q30::unit(part).filter(|_| dot(part, part) >= 16 * 16)
    }

    /// How far the ends of a way go so that it is out of this, if it touched it. `out` leads away from the body.
    fn push(&self, was: [V; 2], now: [V; 2], pins: [bool; 2], out: Dir) -> Option<[V; 2]> {
        // A way that is pinned inside is kept a little less far out than its pin, or it would swing from side to side for ever.
        let held = |(p, pin): (&V, bool)| {
            let far = pin.then(|| i64::from(isqrt_u64(self.off(*p) as u64)));
            far.filter(|far| *far < self.reach)
        };
        let inside = now.iter().zip(pins).filter_map(held).min();
        let reach = inside.map_or(self.reach, |far| far * 15 / 16);
        let [on, there] = self.nearest(now[0], now[1]);
        let gap = sub(at(now, on), at(self.now, there));
        let square = dot(gap, gap);
        if square >= 4 * reach * reach {
            return None;
        }
        let before = sub(at(was, on), at(self.was, there));
        let crossed = dot(gap, before) < 0;
        if !crossed && square >= reach * reach {
            return None;
        }
        let far = i64::from(isqrt_u64(square as u64));
        let by = if far < 16 {
            // Too near to say which way is out, so it goes back to where it came from.
            let dir = self.aside(before, sub(now[1], now[0])).unwrap_or(out);
            let dir = Some(dir).filter(|d| *d != [0; 3]);
            times(dir.unwrap_or([ONE as i32, 0, 0]).map(i64::from), reach, 30)
        } else {
            let deep = if crossed { -reach - far } else { reach - far };
            times(gap, (deep << 24) / far, 24)
        };
        let free = |i: usize, share: i64| if pins[i] { 0 } else { share };
        let shares = [free(0, ONE - on), free(1, on)];
        let under = (shares[0] * shares[0] + shares[1] * shares[1]) >> 30;
        Some(shares.map(|share| times(by, (share << 30) / under.max(ONE / 4), 30)))
    }
}

/// The box with `room` round these places.
fn around(places: [V; 4], room: i64) -> [V; 2] {
    let side = |i: usize| places.map(|p| p[i]);
    let far = |i: usize| side(i).into_iter().max().unwrap_or(0) + room;
    let near = |i: usize| side(i).into_iter().min().unwrap_or(0) - room;
    [std::array::from_fn(near), std::array::from_fn(far)]
}

impl Threads {
    /// Finds what of the bodies could push a sheet of these `groups` and this `thickness`, and which of its `ways`: those whose
    /// box, with where they are headed in this tick, meets that of the solid.
    pub(crate) fn meet(
        &mut self,
        ways: &[[usize; 2]],
        thickness: Fx,
        groups: u32,
        drag: Fx,
        carried: impl Fn(Ends) -> Ends,
    ) {
        self.stirred = false;
        // Often the sheet before was just like this one to the colliders.
        let made_for = Some((thickness, groups, drag));
        if self.made_for == made_for {
            for solid in &mut self.solids {
                (solid.now, solid.near) = (solid.from, false);
            }
        } else {
            self.made_for = made_for;
            self.solids.clear();
            let mine = |b: &&Body| b.groups & groups != 0 && b.radius > Fx::ZERO;
            let bodies = self.bodies.iter().filter(mine);
            (self.solids).extend(bodies.filter_map(|b| Solid::new(b, &carried, thickness)));
        }
        self.pairs.clear();
        self.pairs.resize(ways.len() * self.words, 0);
        if self.solids.is_empty() {
            return;
        }
        let room = (i64::from(thickness.0) << 8) + UNIT / 16;
        for (w, ends) in ways.iter().enumerate() {
            let [a, b] = ends.map(|i| self.at[i]);
            let then = |i: usize| add(self.at[i], self.speed[i].map(|c| c * STEPS));
            let [least, most] = around([a, b, then(ends[0]), then(ends[1])], room);
            for (s, solid) in self.solids.iter_mut().enumerate() {
                let [low, high] = solid.size;
                if (0..3).all(|i| least[i] <= high[i] && low[i] <= most[i]) {
                    self.pairs[w * self.words + s / 64] |= 1 << (s % 64);
                    self.stirred |= solid.moved;
                    solid.near = true;
                }
            }
        }
    }

    /// Pushes the ways out of what they touch, after the small step that brought the solids where they are now.
    pub(crate) fn push_out(&mut self, ways: &[[usize; 2]], is_pin: impl Fn(usize) -> bool) {
        for (w, ends) in ways.iter().enumerate() {
            for n in 0..self.words {
                let mut left = self.pairs[w * self.words + n];
                while left != 0 {
                    let solid = &self.solids[n * 64 + left.trailing_zeros() as usize];
                    left &= left - 1;
                    let was = ends.map(|i| self.was[i]);
                    let now = ends.map(|i| self.at[i]);
                    let out = self.out[ends[1]];
                    if let Some(moves) = solid.push(was, now, ends.map(&is_pin), out) {
                        self.at[ends[0]] = inside(add(now[0], moves[0]));
                        self.at[ends[1]] = inside(add(now[1], moves[1]));
                    }
                }
            }
        }
    }
}
