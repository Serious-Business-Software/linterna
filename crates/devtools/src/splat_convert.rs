//! Turns trained Gaussian splats into the packed form: the engine's axes and units, the splats that matter most, and
//! neighbours next to each other.

use crate::splat_ply::PlySplat;
use anyhow::{Result, ensure};
use assets3d::{MAX_SPLAT_PLACE, SPLATS_IN_BLOCK, Splat3d, SplatBlock3d, SplatCloudAsset3d};
use serde::Deserialize;

/// The most splats that `max_splats` allows.
pub const MOST_SPLATS: usize = 1_000_000;
/// The splats that a cloud keeps when nothing is said.
pub const DEFAULT_SPLATS: usize = 200_000;
/// How far from the origin a splat can be, on each axis, after `scale`.
const FARTHEST: f64 = 16_384.0;

/// The axis of the file that points up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
pub enum SplatUp {
    /// What training writes from COLMAP's cameras.
    #[default]
    #[serde(rename = "-y")]
    MinusY,
    #[serde(rename = "y")]
    Y,
    #[serde(rename = "z")]
    Z,
}

/// How a file becomes a cloud.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SplatSettings {
    pub max_splats: usize,
    pub scale: f64,
    pub up: SplatUp,
}

impl Default for SplatSettings {
    fn default() -> SplatSettings {
        SplatSettings {
            max_splats: DEFAULT_SPLATS,
            scale: 1.0,
            up: SplatUp::default(),
        }
    }
}

/// Where a cloud is put after `up` and `scale`, so that it lies as the game wants it, or over a model.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SplatPlacing {
    /// Degrees about the axis that points up, to the left seen from above.
    pub turn: f64,
    /// Units to move it by, after the turn.
    pub shift: [f64; 3],
}

/// A cloud, the box around it in 1/65536 units, and what was left out.
#[derive(Clone, Debug)]
pub struct Converted {
    pub cloud: SplatCloudAsset3d,
    /// For each splat of the cloud which one of the file it was, or none for one that only fills a block.
    pub from: Vec<Option<usize>>,
    /// Two opposite corners. Of a hundred splats or more, the few that lie far from the rest are not counted.
    pub bounds: [[i32; 3]; 2],
    pub warnings: Vec<String>,
}

struct Placed {
    /// Which of the file's splats it is.
    from: usize,
    pos: [f64; 3],
    /// The standard deviation of the longest axis.
    reach: f64,
    /// How much of a picture the splat fills.
    weight: f64,
    splat: Splat3d,
}

/// `e` to the power of `x`, the same on every machine, which the standard library does not promise.
pub(crate) fn exp(x: f64) -> f64 {
    let x = x.clamp(-700.0, 700.0);
    let halvings = (x / std::f64::consts::LN_2).round();
    let rest = x - halvings * std::f64::consts::LN_2;
    let sum = (1..=16)
        .rev()
        .fold(1.0, |sum, n| 1.0 + sum * rest / f64::from(n));
    sum * f64::from_bits(((halvings as i64 + 1023) as u64) << 52)
}

/// The natural logarithm, by Halley's method on [`exp`].
fn ln(x: f64) -> f64 {
    (0..64).fold(0.0, |y, _| y + 2.0 * (x - exp(y)) / (x + exp(y)))
}

/// The cosine and sine of an angle in degrees, the same on every machine and exact for quarter turns.
fn wave(degrees: f64) -> [f64; 2] {
    let quarters = (degrees / 90.0).round();
    let x = (degrees - quarters * 90.0) * std::f64::consts::PI / 180.0;
    // The series of both, from the last part to the first.
    let series = |first: i32| {
        let parts = (1..=9).rev().map(|n| f64::from(2 * n + first));
        parts.fold(1.0, |sum, n| 1.0 - sum * x * x / (n * (n - 1.0)))
    };
    let (cos, sin) = (series(0), x * series(1));
    match quarters.rem_euclid(4.0) as u8 {
        0 => [cos, sin],
        1 => [-sin, cos],
        2 => [-cos, -sin],
        _ => [sin, -cos],
    }
}

/// A [`SplatPlacing`] with the cosine and sine of its turn, and of half of it.
#[derive(Clone, Copy)]
struct Way {
    turn: [f64; 2],
    half: [f64; 2],
    shift: [f64; 3],
}

impl Way {
    fn place(&self, [x, y, z]: [f64; 3]) -> [f64; 3] {
        let ([cos, sin], by) = (self.turn, self.shift);
        [
            cos * x + sin * z + by[0],
            y + by[1],
            cos * z - sin * x + by[2],
        ]
    }

    fn turn(&self, [x, y, z, w]: [f64; 4]) -> [f64; 4] {
        let [cos, sin] = self.half;
        [
            cos * x + sin * z,
            cos * y + sin * w,
            cos * z - sin * x,
            cos * w - sin * y,
        ]
    }
}

/// The turn of the file's axes to the engine's, as `w` and `x`: all of them turn about x.
fn axes(up: SplatUp) -> [f64; 2] {
    let half = std::f64::consts::FRAC_1_SQRT_2;
    match up {
        SplatUp::MinusY => [0.0, 1.0],
        SplatUp::Y => [1.0, 0.0],
        SplatUp::Z => [half, -half],
    }
}

fn byte(v: f64) -> u8 {
    v.round().clamp(0.0, 255.0) as u8
}

/// The splat in the engine's axes, or none when its numbers make no sense or are out of reach.
fn place(
    (from, s): (usize, &PlySplat),
    log_scale: f64,
    set: &SplatSettings,
    to: Option<Way>,
) -> Option<Placed> {
    let [x, y, z] = s.pos.map(|v| f64::from(v) * set.scale);
    let pos = match set.up {
        SplatUp::MinusY => [x, -y, -z],
        SplatUp::Y => [x, y, z],
        SplatUp::Z => [x, z, -y],
    };
    let pos = to.as_ref().map_or(pos, |to| to.place(pos));
    let [w, i, j, k] = s.turn.map(f64::from);
    let ([a, b], length) = (axes(set.up), (w * w + i * i + j * j + k * k).sqrt());
    let numbers = s.harmonic.iter().chain(&s.log_size).chain([&s.opacity]);
    let sound = pos.iter().all(|v| v.abs() <= FARTHEST) && length > 0.0 && length.is_finite();
    if !sound || !numbers.into_iter().all(|v| v.is_finite()) {
        return None;
    }
    // The product of the two turns, as x, y, z and w, of which the largest is left out.
    let turn = [a * i + b * w, a * j - b * k, a * k + b * j, a * w - b * i].map(|v| v / length);
    let turn = to.as_ref().map_or(turn, |to| to.turn(turn));
    let left_out = (0..4).fold(0, |m, n| if turn[n].abs() > turn[m].abs() { n } else { m });
    let to_byte = 127.0 * std::f64::consts::SQRT_2 * if turn[left_out] < 0.0 { -1.0 } else { 1.0 };
    let mut kept = (0..4)
        .filter(|&n| n != left_out)
        .map(|n| byte(128.0 + turn[n] * to_byte));
    let turn = [(); 3].map(|()| kept.next().unwrap_or(128));

    let size = s
        .log_size
        .map(|v| byte((f64::from(v) + log_scale + 10.0) * 16.0));
    let mut logs = size.map(|v| f64::from(v) / 16.0 - 10.0);
    logs.sort_by(f64::total_cmp);
    let opacity = 1.0 / (1.0 + exp(-f64::from(s.opacity)));
    let [red, green, blue] = s.harmonic.map(|v| {
        // The first spherical harmonic is one number everywhere: 1 / (2 sqrt(pi)).
        byte((0.5 + 0.282_094_791_773_878_14 * f64::from(v)) * 255.0)
    });
    Some(Placed {
        from,
        pos,
        reach: exp(logs[2]),
        weight: opacity * exp(logs[1] + logs[2]),
        splat: Splat3d {
            place: [0; 3],
            left_out: left_out as u8,
            turn,
            size,
            color: [red, green, blue, byte(opacity * 255.0)],
        },
    })
}

/// The lowest and highest of every axis.
fn corners(all: &[Placed], reach: f64) -> [[f64; 3]; 2] {
    let mut out = [[f64::INFINITY; 3], [f64::NEG_INFINITY; 3]];
    for p in all {
        let far = p.reach * reach;
        out[0] = [0, 1, 2].map(|n| out[0][n].min(p.pos[n] - far));
        out[1] = [0, 1, 2].map(|n| out[1][n].max(p.pos[n] + far));
    }
    out
}

/// The box that is five times as wide as the middle 98 in a hundred splats, and has them in its middle.
fn crowd(all: &[Placed]) -> [[f64; 3]; 2] {
    let sides = [0, 1, 2].map(|n| {
        let mut line: Vec<f64> = all.iter().map(|p| p.pos[n]).collect();
        line.sort_by(f64::total_cmp);
        let (low, high) = (
            line[line.len() / 100],
            line[line.len() - 1 - line.len() / 100],
        );
        [low - 2.0 * (high - low), high + 2.0 * (high - low)]
    });
    [0, 1].map(|end| sides.map(|side| side[end]))
}

/// Orders the splats along a Morton curve, so that neighbours in the list are neighbours in space.
fn along_curve(all: &mut [Placed]) {
    let [low, high] = corners(all, 0.0);
    let width = (0..3)
        .map(|n| high[n] - low[n])
        .fold(f64::MIN_POSITIVE, f64::max);
    all.sort_by_cached_key(|p| {
        let cell = [0, 1, 2].map(|n| ((p.pos[n] - low[n]) / width * 2_097_151.0) as u64);
        (0..63).fold(0u64, |key, bit| {
            key | (cell[bit % 3] >> (bit / 3) & 1) << bit
        })
    });
}

/// Puts splats that lie together into blocks, the ones that cover most first, so that a renderer can leave out the rest.
fn store(all: &mut [Placed], cloud: &mut SplatCloudAsset3d, from: &mut Vec<Option<usize>>) {
    for block in all.chunks_mut(SPLATS_IN_BLOCK) {
        block.sort_by(|a, b| b.weight.total_cmp(&a.weight));
        from.extend(block.iter().map(|p| Some(p.from)));
        let [low, high] = corners(block, 0.0);
        let origin = low.map(|v| v as f32);
        let width = (0..3)
            .map(|n| high[n] - f64::from(origin[n]))
            .fold(0.0, f64::max);
        let step = (width / f64::from(MAX_SPLAT_PLACE)) as f32;
        cloud.blocks.push(SplatBlock3d {
            origin: origin.map(f32::to_bits),
            step: step.to_bits(),
        });
        let one = f64::from(step).max(f64::MIN_POSITIVE);
        cloud.splats.extend(block.iter().map(|p| {
            let place = |n: usize| ((p.pos[n] - f64::from(origin[n])) / one).round();
            let place = [0, 1, 2].map(|n| place(n).clamp(0.0, f64::from(MAX_SPLAT_PLACE)) as u16);
            Splat3d { place, ..p.splat }
        }));
    }
}

/// Makes a cloud of the splats of a file.
pub fn convert(splats: &[PlySplat], set: &SplatSettings) -> Result<Converted> {
    convert_placed(splats, set, &SplatPlacing::default())
}

/// The same, and puts it somewhere.
pub fn convert_placed(
    splats: &[PlySplat],
    set: &SplatSettings,
    to: &SplatPlacing,
) -> Result<Converted> {
    ensure!(
        (1..=MOST_SPLATS).contains(&set.max_splats),
        "max_splats must be from 1 to {MOST_SPLATS}"
    );
    ensure!(
        (0.0001..=10_000.0).contains(&set.scale),
        "scale must be from 0.0001 to 10000"
    );
    let SplatPlacing { turn, shift } = *to;
    ensure!(turn.abs() <= 360.0, "turn must be from -360 to 360");
    ensure!(
        shift.iter().all(|v| v.abs() <= FARTHEST),
        "move must be at most {FARTHEST} on each axis"
    );
    let log_scale = ln(set.scale);
    // One that stays has the bytes that it always had, also where they say -0.
    let to = (*to != SplatPlacing::default()).then(|| Way {
        turn: wave(turn),
        half: wave(turn / 2.0),
        shift,
    });
    let mut all: Vec<Placed> = splats
        .iter()
        .enumerate()
        .filter_map(|s| place(s, log_scale, set, to))
        .collect();
    let mut warnings = Vec::new();
    let mut warn = |count: usize, why: &str| {
        if count > 0 {
            warnings.push(format!(
                "left out {count} of {} splats: {why}",
                splats.len()
            ));
        }
    };
    warn(
        splats.len() - all.len(),
        "not finite, or more than 16384 units away",
    );
    let sound = all.len();
    all.retain(|p| p.splat.color[3] > 0);
    warn(sound - all.len(), "too faint to see");
    if all.len() > set.max_splats {
        warn(
            all.len() - set.max_splats,
            "the smallest and faintest over max_splats",
        );
        // File indices are unique, so selection at the cutoff and the final
        // prefix order both match a stable descending sort, even for ties.
        let rank = |a: &Placed, b: &Placed| b.weight.total_cmp(&a.weight).then(a.from.cmp(&b.from));
        if all.is_sorted_by(|a, b| !a.weight.total_cmp(&b.weight).is_lt()) {
            all.truncate(set.max_splats);
        } else if set.max_splats <= all.len() / 2 {
            all.select_nth_unstable_by(set.max_splats, rank);
            all.truncate(set.max_splats);
            all.sort_unstable_by(rank);
        } else {
            all.sort_by(|a, b| b.weight.total_cmp(&a.weight));
            all.truncate(set.max_splats);
        }
    }
    ensure!(!all.is_empty(), "no splat of the file can be seen");

    // One splat far away would stretch its block, and its neighbours there would lose their places to rounding.
    let [low, high] = crowd(&all);
    let near = |p: &Placed| (0..3).all(|n| p.pos[n] >= low[n] && p.pos[n] <= high[n]);
    let (mut near, mut far): (Vec<_>, Vec<_>) = all.into_iter().partition(near);
    along_curve(&mut near);
    along_curve(&mut far);
    let (mut cloud, mut from) = (SplatCloudAsset3d::default(), Vec::new());
    store(&mut near, &mut cloud, &mut from);
    if !far.is_empty() {
        // Splats that cannot be seen fill the last block of the others.
        let full = cloud.splats.len().next_multiple_of(SPLATS_IN_BLOCK);
        cloud.splats.resize(full, Splat3d::default());
        from.resize(full, None);
        store(&mut far, &mut cloud, &mut from);
    }
    let bounds = corners(&near, 1.0).map(|c| c.map(|v| (v * 65_536.0).round() as i32));
    Ok(Converted {
        cloud,
        from,
        bounds,
        warnings,
    })
}

#[test]
fn capped_conversion_breaks_ties_in_file_order() {
    let input: Vec<_> = (0..128)
        .map(|i| PlySplat {
            pos: [0.0; 3],
            harmonic: [0.0; 3],
            opacity: (i % 3) as f32,
            log_size: [-2.0; 3],
            turn: [1.0, 0.0, 0.0, 0.0],
        })
        .collect();
    for max_splats in [1, 17, 64, 65, 127] {
        let set = SplatSettings {
            max_splats,
            ..Default::default()
        };
        let result = convert(&input, &set).unwrap();
        let mut expected: Vec<_> = (0..input.len()).collect();
        expected.sort_by_key(|i| std::cmp::Reverse(i % 3));
        expected.truncate(max_splats);
        assert_eq!(
            result.from.into_iter().flatten().collect::<Vec<_>>(),
            expected
        );
    }
}
