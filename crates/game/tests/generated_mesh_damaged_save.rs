//! A saved mesh with too much in it is refused while it is read, not after all of it is in memory.

use game::d3::GeneratedMesh3d;
use std::io::{Cursor, Read};

/// The save ends in the middle of the list, right after one item too many. Whoever reads on finds the end instead.
#[test]
fn reading_stops_at_the_first_item_too_many() {
    let most = GeneratedMesh3d::MAX_VERTICES;
    let items = "[0,0,0],".repeat(most + 1);
    let save = Cursor::new("{\"positions\":[").chain(Cursor::new(items));
    let error = serde_json::from_reader::<_, GeneratedMesh3d>(save).unwrap_err();
    let wanted = "a list of a mesh has at most 1048576: split the mesh";
    assert!(error.to_string().starts_with(wanted), "{error}");
}
