//! The UI contract's packed sizes (Clarifications): the default font carries every size the default theme and
//! the text scale ladder can pick, in one atlas no larger than 2048 by 2048, with the old sizes unchanged.

use game::text::{FontId, measure};

#[test]
fn the_default_font_packs_the_ui_size_ladder() {
    let font = FontId::DEFAULT.font();
    assert_eq!(
        font.sizes().collect::<Vec<_>>(),
        [12, 16, 20, 24, 32, 40, 48, 64]
    );
    let [w, h] = font.atlas_size;
    assert!(w <= 2048 && h <= 2048, "atlas {w} by {h}");
}

#[test]
fn every_packed_size_measures_text_and_grows_with_size() {
    let font = FontId::DEFAULT.font();
    let mut last = 0;
    for px in font.sizes() {
        let size = font.size(px).unwrap();
        let width = measure(size, "Lantern Tactics").0;
        assert!(width > last, "{px} px measures {width}");
        last = width;
        assert!(size.has('A') && size.has('?'), "{px} px");
    }
}
