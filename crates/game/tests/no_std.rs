use std::path::{Path, PathBuf};

/// Every Rust file under `dir`.
fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// The crate is built from `core` and `alloc`, so it runs on a handheld with no operating system. The standard
/// library may be named only where a file system or a lock is needed, behind the `std` feature.
#[test]
fn only_named_files_use_the_standard_library() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let lib = std::fs::read_to_string(src.join("lib.rs")).unwrap();
    assert!(
        lib.lines().any(|l| l == "#![no_std]"),
        "lib.rs is not no_std"
    );
    let mut files = Vec::new();
    sources(&src, &mut files);
    assert!(files.len() > 5, "{files:?}");
    let mut using: Vec<String> = Vec::new();
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap();
        let code = text.lines().filter(|l| !l.trim_start().starts_with("//"));
        if code.into_iter().any(|l| l.contains("std::")) {
            let name = file.strip_prefix(&src).unwrap().to_string_lossy();
            using.push(name.replace('\\', "/"));
        }
    }
    using.sort();
    let allowed: [&str; 3] = ["regression.rs", "repro.rs", "save/slots.rs"];
    assert_eq!(using, allowed);
}

/// Two kinds of item may share an id in one space; the same kind twice is reported once, in order of first repeat.
#[test]
fn repeated_ids_are_listed_once_by_space_and_kind() {
    use game::{Color, DrawItem, DrawList, Fx, Space, WorldPos};
    let circle = || DrawItem::Circle {
        center: WorldPos::default(),
        radius: Fx::ONE,
        color: Color::White,
    };
    let number = || DrawItem::Number {
        pos: WorldPos::default(),
        value: 1,
        digit_height: Fx::ONE,
        color: Color::White,
    };
    let mut list = DrawList::default();
    for id in [7, 3] {
        list.push(id, false, circle());
        list.push(id, false, number());
        list.push_in(Space::Screen, id, false, circle());
    }
    assert_eq!(list.duplicate_ids(), []);
    for id in [3, 3, 7] {
        list.push(id, false, number());
    }
    assert_eq!(list.duplicate_ids(), [(Space::World, 3), (Space::World, 7)]);
}
