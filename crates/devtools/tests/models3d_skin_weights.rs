//! Making a part that bends simpler keeps what its bones would pull apart.

mod support {
    pub mod tube;
}

use support::tube::{AROUND, THICK, smooth, versions};

#[test]
fn a_bending_part_is_made_much_simpler() {
    let [all] = versions(smooth, 128, [0.5]);
    let full = 2 * AROUND * 128;
    assert!(all.len() >= 4, "{all:?}");
    assert!(all[3].0 * 14 < full, "{all:?}");
    // Half the triangles lose less than a fiftieth of the thickness. It was a sixteenth.
    assert!(all[0].2 < THICK * 0.02, "{all:?}");
}
