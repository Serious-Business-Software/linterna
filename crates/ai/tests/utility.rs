use std::collections::BTreeSet;

use ai::{
    Combine, Consideration, Curve, UtilityOption, choose_best, choose_weighted, pick_best,
    pick_weighted, score_considerations, score_options,
};
use fixed::Fx;

const HALF: Fx = Fx(32_768);

#[test]
fn response_curves_map_progress_to_a_weight() {
    assert_eq!(Curve::Linear.apply(Fx(16_384)), Fx(16_384));
    assert_eq!(Curve::Step.apply(Fx(32_767)), Fx::ZERO);
    assert_eq!(Curve::Step.apply(HALF), Fx::ONE);
    assert_eq!(Curve::InQuad.apply(HALF), Fx(16_384));
    assert_eq!(Curve::OutQuad.apply(HALF), Fx(49_152));
    assert_eq!(Curve::InOutQuad.apply(HALF), HALF);
    assert_eq!(Curve::InCubic.apply(HALF), Fx(8_192));
    assert_eq!(Curve::OutCubic.apply(HALF), Fx(57_344));
    assert_eq!(Curve::InOutCubic.apply(HALF), HALF);
}

#[test]
fn considerations_multiply_or_average() {
    let first = Consideration::new(HALF, Fx::from_int(2), Curve::Linear);
    let second = Consideration::new(HALF, Fx::ONE, Curve::Linear);
    let both = [first, second];

    assert_eq!(first.score(), Fx::ONE);
    assert_eq!(score_considerations(&both, Combine::Multiply), HALF);
    assert_eq!(score_considerations(&both, Combine::Average), Fx(49_152));
    assert_eq!(score_considerations(&[], Combine::Multiply), Fx::ONE);
    assert_eq!(score_considerations(&[], Combine::Average), Fx::ZERO);
}

#[test]
fn best_pick_breaks_ties_by_the_lowest_index() {
    assert_eq!(pick_best(&[]), None);
    assert_eq!(pick_best(&[Fx(100), Fx(200), Fx(200), Fx(50)]), Some(1));
    assert_eq!(pick_best(&[Fx(7), Fx(7), Fx(7)]), Some(0));

    let options = [
        UtilityOption::new().with(Consideration::new(Fx::ZERO, Fx::ONE, Curve::Linear)),
        UtilityOption::new().with(Consideration::new(HALF, Fx::ONE, Curve::Linear)),
        UtilityOption::new().with(Consideration::new(Fx::ONE, Fx::ONE, Curve::Linear)),
    ];
    assert_eq!(
        score_options(&options, Combine::Multiply),
        [Fx::ZERO, HALF, Fx::ONE]
    );
    assert_eq!(choose_best(&options, Combine::Multiply), Some(2));
}

#[test]
fn weighted_pick_is_seeded_and_uses_only_positive_weights() {
    let scores = [Fx::ONE, Fx::ZERO, Fx::ONE];
    let first = pick_weighted(&scores, 7, 3, 11, 5);
    let again = pick_weighted(&scores, 7, 3, 11, 5);
    assert_eq!(first, again);
    assert!(matches!(first, Some(0) | Some(2)));

    let picks: BTreeSet<usize> = (0..64)
        .filter_map(|seed| pick_weighted(&scores, seed, 0, 0, 0))
        .collect();
    assert_eq!(picks.len(), 2);

    assert_eq!(pick_weighted(&[Fx::ZERO, Fx::ZERO], 1, 2, 3, 4), None);
    assert_eq!(
        pick_weighted(&[Fx::ZERO, Fx::from_int(5)], 1, 2, 3, 4),
        Some(1)
    );

    let options = [
        UtilityOption::new().with(Consideration::new(Fx::ZERO, Fx::ONE, Curve::Linear)),
        UtilityOption::new().with(Consideration::new(HALF, Fx::ONE, Curve::Linear)),
    ];
    assert_eq!(
        choose_weighted(&options, Combine::Multiply, 1, 2, 3, 4),
        Some(1)
    );
}
