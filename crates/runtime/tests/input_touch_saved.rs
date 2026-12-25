//! A player's touch layout is saved as a small document of its own and read back, whatever happened to it (TC-4).

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use game::touch_controls::{TouchChange, TouchControl, TouchLayout};
use runtime::input::{TouchFile, TouchStore, decode_touch_layout, encode_touch_layout};

fn moved() -> TouchLayout {
    let mut layout = TouchLayout::default();
    let change = TouchChange {
        shift: [-40, 25],
        size: 130,
    };
    layout.set_change(TouchControl::Action, change);
    layout.set_opacity(60);
    layout.swapped = true;
    layout
}

/// A folder of this call's own that does not exist yet.
fn folder(name: &str) -> PathBuf {
    static CALLS: AtomicU32 = AtomicU32::new(0);
    let call = CALLS.fetch_add(1, Ordering::Relaxed);
    let id = std::process::id();
    std::env::temp_dir().join(format!("linterna-touch-{name}-{id}-{call}"))
}

#[test]
fn a_layout_reads_back_as_it_was_saved() {
    for layout in [TouchLayout::default(), moved()] {
        let text = encode_touch_layout(&layout);
        assert_eq!(decode_touch_layout(&text), (layout, vec![]), "{text}");
    }
}

#[test]
fn the_saved_document_keeps_its_format() {
    let text = r#"{"version": 1, "swapped": true, "opacity": 60,
        "controls": {"action": {"shift": [-40, 25], "size": 130}}}"#;
    assert_eq!(decode_touch_layout(text), (moved(), vec![]));
}

#[test]
fn a_damaged_part_costs_only_itself() {
    let text = r#"{"version": 1, "swapped": true, "opacity": "faint",
        "controls": {"stick": {"shift": [1]}, "action": {"shift": [-40, 25], "size": 130}}}"#;
    let (layout, problems) = decode_touch_layout(text);
    let change = moved().change(TouchControl::Action);
    assert_eq!(layout.change(TouchControl::Action), change);
    assert!(layout.swapped);
    assert_eq!(layout.opacity(), 100);
    let expected = [
        "the touch layout's opacity cannot be read",
        "the touch layout's stick cannot be read",
    ];
    assert_eq!(problems, expected);
}

#[test]
fn text_that_is_no_layout_gives_the_default_and_says_why() {
    for text in ["", "{", "[]", "7", r#"{"version": 2, "swapped": true}"#] {
        let (layout, problems) = decode_touch_layout(text);
        assert!(layout.is_default(), "{text}");
        assert_eq!(problems.len(), 1, "{text}");
    }
}

#[test]
fn numbers_out_of_range_are_brought_back() {
    let text = r#"{"version": 1, "opacity": 9000,
        "controls": {"start": {"shift": [0, 0], "size": 99999999}}}"#;
    let (layout, problems) = decode_touch_layout(text);
    assert_eq!(problems, [""; 0]);
    assert_eq!(layout.opacity(), 100);
    assert_eq!(layout.change(TouchControl::Start).size, 200);
}

#[test]
fn a_file_is_made_with_its_folder_and_replaced_whole() {
    let dir = folder("file");
    let mut file = TouchFile::in_dir(&dir);
    assert_eq!(file.load(), Ok(None));
    file.save("one").expect("the first save makes the folder");
    file.save("two").expect("a later save replaces the text");
    assert_eq!(file.load(), Ok(Some("two".to_owned())));
    let names: Vec<_> = std::fs::read_dir(&dir)
        .expect("the folder is there")
        .map(|entry| entry.expect("an entry").file_name())
        .collect();
    assert_eq!(names, ["touch.json"], "no temporary file stays");
    std::fs::remove_dir_all(&dir).expect("the folder is this test's own");
}

#[test]
fn a_folder_that_cannot_be_made_is_an_error_with_the_path() {
    let dir = folder("blocked");
    std::fs::write(&dir, "a file where the folder should be").expect("a temporary file");
    let error = TouchFile::in_dir(&dir).save("one").expect_err("no folder");
    assert!(error.contains("touch.json cannot be written"), "{error}");
    std::fs::remove_file(&dir).expect("the file is this test's own");
}
