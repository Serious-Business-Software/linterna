//! A clip in virtual pixels cuts whole pixels of the picture, inside the letterbox unless the screen bleeds.

use game::ClipRect;
use render_core::scissor::{clip_scissor, clip_scissor_in};

#[test]
fn a_clip_maps_through_the_letterbox_and_stops_at_its_edge() {
    let clip = ClipRect::new(640, 360, 1280, 90);
    assert_eq!(clip_scissor(clip, [10, 20, 320, 180]), [170, 110, 160, 22]);
}

#[test]
fn with_bleed_a_clip_reaches_the_edge_of_the_picture() {
    let clip = ClipRect::new(640, 360, 1280, 90);
    let bleed = Some([0, 0, 400, 220]);
    let wide = clip_scissor_in(clip, [10, 20, 320, 180], [1280, 720], bleed);
    assert_eq!(wide, [170, 110, 230, 22]);
}
