//! Images at twice their size are copied 32 pixels at a time too, and at any other size nothing is worked out twice for a
//! pixel. They come out as the plain rule for each pixel says.

mod atlas;
mod copies;

use copies::compare;
use game::one_bit::OneBit;

#[test]
fn art_at_twice_its_size_is_copied_too() {
    for look in [OneBit::PATTERN, OneBit::THRESHOLD] {
        assert_eq!(compare(look, 2, 400, Some(2)), 0);
    }
}

#[test]
fn any_other_size_takes_the_nearest_pixels() {
    assert_eq!(compare(OneBit::PATTERN, 3, 600, None), 0);
    assert_eq!(compare(OneBit::PATTERN, 4, 100, Some(3)), 0);
}
