//! A subscription level that a higher one replaced is finished and never reported as bought (HS-14e, services
//! contract rule 15).
use devtools::ios_xcode::write_spec;
use std::fs;
use std::sync::atomic::{AtomicU32, Ordering};

/// The services framework's Swift, as a game that sells gets it.
fn swift() -> String {
    static CALLS: AtomicU32 = AtomicU32::new(0);
    let n = CALLS.fetch_add(1, Ordering::SeqCst);
    let root = std::env::temp_dir().join(format!("ios_store_upgraded-{}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("src/main.rs"), "fn main() {}\n").unwrap();
    let manifest = "[package]\nname = \"shop\"\nversion = \"1.0.0\"\nedition = \"2024\"\n\
        [package.metadata.linterna]\nservices = [\"store\"]\n[workspace]\n";
    fs::write(root.join("Cargo.toml"), manifest).unwrap();
    let (dir, _) = write_spec(&root, "shop", None).unwrap();
    let swift = fs::read_to_string(dir.join("LinternaServices/LinternaServices.swift")).unwrap();
    fs::remove_dir_all(&root).unwrap();
    swift
}

#[test]
fn a_replaced_level_is_finished_and_not_granted() {
    let swift = swift();
    let take = swift.split("private func take(").nth(1).unwrap();
    let take = take.split("private func list(").next().unwrap();
    let upgraded = take
        .split("} else if transaction.isUpgraded {")
        .nth(1)
        .expect("no upgrade check");
    let upgraded = upgraded.split("} else").next().unwrap();
    assert!(
        upgraded.contains("await transaction.finish()"),
        "{upgraded}"
    );
    assert!(upgraded.contains("await owned()"), "{upgraded}");
    assert!(!upgraded.contains("bought("), "{upgraded}");
}
