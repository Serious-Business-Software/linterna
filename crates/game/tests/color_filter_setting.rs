//! Q-4: a game offers a colour vision filter with one call. `RenderPlan::color_filter` adds the filter at full
//! strength to the end of the Final stage and `Off` adds nothing, and the filter reads and writes as snake_case JSON
//! with `Off` as the default, so it can sit in a game's saved config.

use game::render::{ColorFilter, PostPass, PostStage, RenderPlan};

#[test]
fn the_filter_goes_last_in_the_final_stage() {
    let mut plan = RenderPlan::default();
    plan.post(PostStage::Final, PostPass::Pixelate { cell: 2 });
    plan.color_filter(ColorFilter::Deuteranopia);
    let last = plan.passes(PostStage::Final);
    assert_eq!(last.len(), 2);
    assert_eq!(
        last[1],
        PostPass::ColorFilter {
            filter: ColorFilter::Deuteranopia,
            strength: 255,
        }
    );
    assert!(plan.passes(PostStage::World).is_empty());
}

#[test]
fn off_adds_nothing() {
    let mut plan = RenderPlan::default();
    plan.color_filter(ColorFilter::Off);
    assert!(plan.is_default());
    assert_eq!(ColorFilter::default(), ColorFilter::Off);
}

#[test]
fn every_filter_round_trips_through_json() {
    assert_eq!(ColorFilter::ALL.len(), 8);
    assert_eq!(ColorFilter::ALL[0], ColorFilter::Off);
    let text = serde_json::to_string(&ColorFilter::SimulateTritanopia).unwrap();
    assert_eq!(text, "\"simulate_tritanopia\"");
    for f in ColorFilter::ALL {
        let text = serde_json::to_string(&f).unwrap();
        assert_eq!(serde_json::from_str::<ColorFilter>(&text).unwrap(), f);
    }
    let high: ColorFilter = serde_json::from_str("\"high_contrast\"").unwrap();
    assert_eq!(high, ColorFilter::HighContrast);
}
