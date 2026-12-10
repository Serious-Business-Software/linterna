//! The guide's render examples compile with only the prelude: colours, quality tiers and colour vision filters.

use linterna::prelude::*;

#[test]
fn the_prelude_names_rgba_quality_and_color_filter() {
    let flash = Rgba::new(255, 255, 255, 255);
    assert_eq!(flash, Rgba::new(255, 255, 255, 255));
    let tier = Quality::Reduced;
    assert_ne!(tier, Quality::Full);
    let mut plan = RenderPlan::default();
    plan.color_filter(ColorFilter::Deuteranopia);
    assert!(!plan.is_default());
}
