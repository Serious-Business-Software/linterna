//! Images at their own size are copied 32 pixels at a time in any colour, half clear, mirrored, clipped and blended, and
//! come out as the plain rule for each pixel says.

mod atlas;
mod copies;

use copies::compare;
use game::one_bit::OneBit;

#[test]
fn art_at_its_own_size_is_copied_whatever_its_colour() {
    for look in [OneBit::PATTERN, OneBit::THRESHOLD] {
        assert_eq!(compare(look, 1, 400, Some(1)), 0);
    }
}
