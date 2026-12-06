//! Fixed-point utility scoring with deterministic selection.

use fixed::{Ease, Fx, ease, rand};
use serde::{Deserialize, Serialize};

/// A response curve that maps progress in `0..=1` to a weight in `0..=1`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Curve {
    Linear,
    /// Zero below one half and one at or above it.
    Step,
    InQuad,
    OutQuad,
    InOutQuad,
    InCubic,
    OutCubic,
    InOutCubic,
    OutBack,
}

impl Curve {
    /// Evaluates the curve, clamping the input to `0..=1`.
    pub fn apply(self, progress: Fx) -> Fx {
        let progress = progress.clamp(Fx::ZERO, Fx::ONE);
        match self {
            Curve::Linear => progress,
            Curve::Step => {
                if progress.raw() >= Fx::ONE.raw() / 2 {
                    Fx::ONE
                } else {
                    Fx::ZERO
                }
            }
            Curve::InQuad => ease(Ease::InQuad, progress),
            Curve::OutQuad => ease(Ease::OutQuad, progress),
            Curve::InOutQuad => ease(Ease::InOutQuad, progress),
            Curve::InCubic => ease(Ease::InCubic, progress),
            Curve::OutCubic => ease(Ease::OutCubic, progress),
            Curve::InOutCubic => ease(Ease::InOutCubic, progress),
            Curve::OutBack => ease(Ease::OutBack, progress),
        }
    }
}

impl From<Ease> for Curve {
    fn from(value: Ease) -> Self {
        match value {
            Ease::Linear => Curve::Linear,
            Ease::InQuad => Curve::InQuad,
            Ease::OutQuad => Curve::OutQuad,
            Ease::InOutQuad => Curve::InOutQuad,
            Ease::InCubic => Curve::InCubic,
            Ease::OutCubic => Curve::OutCubic,
            Ease::InOutCubic => Curve::InOutCubic,
            Ease::OutBack => Curve::OutBack,
        }
    }
}

/// One weighted response curve. Its score is `curve(input) * weight`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Consideration {
    #[serde(with = "crate::serde_fx")]
    pub input: Fx,
    #[serde(with = "crate::serde_fx")]
    pub weight: Fx,
    pub curve: Curve,
}

impl Consideration {
    /// Creates a consideration from progress, weight and response curve.
    pub fn new(input: Fx, weight: Fx, curve: Curve) -> Self {
        Self {
            input,
            weight,
            curve,
        }
    }

    /// Creates a linear consideration.
    pub fn linear(input: Fx, weight: Fx) -> Self {
        Self::new(input, weight, Curve::Linear)
    }

    /// Evaluates this consideration.
    pub fn score(self) -> Fx {
        self.curve.apply(self.input).mul(self.weight)
    }
}

/// How several considerations become one option score.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Combine {
    /// Multiply every consideration. An empty list scores one.
    Multiply,
    /// Average every consideration. An empty list scores zero.
    Average,
}

/// One option in a utility decision, made of weighted considerations.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UtilityOption {
    pub considerations: Vec<Consideration>,
}

impl UtilityOption {
    /// An option with no considerations.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a consideration.
    pub fn with(mut self, consideration: Consideration) -> Self {
        self.considerations.push(consideration);
        self
    }

    /// Adds a consideration in place.
    pub fn push(&mut self, consideration: Consideration) {
        self.considerations.push(consideration);
    }

    /// Scores this option with the chosen combination rule.
    pub fn score(&self, combine: Combine) -> Fx {
        score_considerations(&self.considerations, combine)
    }
}

/// Combines the considerations of one option.
pub fn score_considerations(considerations: &[Consideration], combine: Combine) -> Fx {
    match combine {
        Combine::Multiply => considerations
            .iter()
            .fold(Fx::ONE, |score, item| score.mul(item.score())),
        Combine::Average => {
            if considerations.is_empty() {
                return Fx::ZERO;
            }
            let sum: i64 = considerations
                .iter()
                .map(|item| i64::from(item.score().raw()))
                .sum();
            Fx((sum / considerations.len() as i64) as i32)
        }
    }
}

/// Scores every option in order.
pub fn score_options(options: &[UtilityOption], combine: Combine) -> Vec<Fx> {
    options.iter().map(|option| option.score(combine)).collect()
}

/// Picks the highest score, breaking ties by the lowest index.
pub fn pick_best(scores: &[Fx]) -> Option<usize> {
    let mut best: Option<usize> = None;
    for (index, &score) in scores.iter().enumerate() {
        if best.is_none_or(|chosen| score > scores[chosen]) {
            best = Some(index);
        }
    }
    best
}

/// Picks a score proportionally to its positive raw weight. The result depends only on the
/// scores and the four deterministic random inputs.
pub fn pick_weighted(scores: &[Fx], seed: u32, tick: u32, id: u32, stream: u32) -> Option<usize> {
    let total: u64 = scores
        .iter()
        .map(|score| u64::from(score.raw().max(0) as u32))
        .sum();
    if total == 0 {
        return None;
    }
    let high = u64::from(rand(seed, tick, id, stream));
    let low = u64::from(rand(seed, tick, id, stream.wrapping_add(1)));
    let random = (high << 32) | low;
    let mut target = ((u128::from(random) * u128::from(total)) >> 64) as u64;
    for (index, &score) in scores.iter().enumerate() {
        let weight = u64::from(score.raw().max(0) as u32);
        if target < weight {
            return Some(index);
        }
        target -= weight;
    }
    scores.iter().rposition(|score| score.raw() > 0)
}

/// Scores the options and picks the best, with the lowest index on a tie.
pub fn choose_best(options: &[UtilityOption], combine: Combine) -> Option<usize> {
    let scores = score_options(options, combine);
    pick_best(&scores)
}

/// Scores the options and picks one by seeded weight.
pub fn choose_weighted(
    options: &[UtilityOption],
    combine: Combine,
    seed: u32,
    tick: u32,
    id: u32,
    stream: u32,
) -> Option<usize> {
    let scores = score_options(options, combine);
    pick_weighted(&scores, seed, tick, id, stream)
}
