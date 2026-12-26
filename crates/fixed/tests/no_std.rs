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
/// library may be named only nowhere, behind the `std` feature.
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
    let allowed: [&str; 0] = [];
    assert_eq!(using, allowed);
}
