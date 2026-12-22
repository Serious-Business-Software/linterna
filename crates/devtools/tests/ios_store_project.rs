//! A game whose manifest lists the `store` service gets the `LinternaServices` framework in its Xcode project, and
//! the scheme runs with `Products.storekit` once that file is there (HS-14a). Other games' projects are unchanged.

use devtools::ios_xcode::write_spec;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

fn repo(metadata: &str) -> PathBuf {
    static CALLS: AtomicU32 = AtomicU32::new(0);
    let n = CALLS.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("ios-store-{}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(dir.join("src/main.rs"), "fn main() {}\n").unwrap();
    let manifest = format!(
        "[package]\nname = \"shop\"\nversion = \"1.0.0\"\nedition = \"2024\"\n{metadata}[workspace]\n"
    );
    fs::write(dir.join("Cargo.toml"), manifest).unwrap();
    dir
}

const SELLS: &str = "[package.metadata.linterna]\nservices = [\"store\"]\n";

#[test]
fn a_game_that_sells_gets_the_swift_framework_and_embeds_it() {
    let root = repo(SELLS);
    let (dir, _) = write_spec(&root, "shop", None).unwrap();
    let yml = fs::read_to_string(dir.join("project.yml")).unwrap();
    let dependency = "    dependencies:\n      - target: LinternaServices\n        embed: true\n        link: false\n";
    assert!(yml.contains(dependency), "{yml}");
    assert!(yml.contains("  LinternaServices:\n    type: framework\n    platform: iOS\n"));
    assert!(yml.contains("SWIFT_VERSION: \"6.0\""));
    assert!(yml.contains("PRODUCT_BUNDLE_IDENTIFIER: dev.seriousbusiness.Shop.services"));
    assert!(yml.contains("    scheme: {}\n"));
    assert!(!yml.contains("Products.storekit"));
    let swift = fs::read_to_string(dir.join("LinternaServices/LinternaServices.swift")).unwrap();
    assert!(swift.contains("@objc(LinternaServices)"));
}

#[test]
fn the_scheme_uses_the_storekit_file_when_there_is_one() {
    let root = repo(SELLS);
    let (dir, _) = write_spec(&root, "shop", None).unwrap();
    fs::write(dir.join("Products.storekit"), "{}").unwrap();
    write_spec(&root, "shop", None).unwrap();
    let yml = fs::read_to_string(dir.join("project.yml")).unwrap();
    let scheme = "    scheme:\n      storeKitConfiguration: Products.storekit\n";
    assert!(yml.contains(scheme), "{yml}");
}

#[test]
fn a_game_that_sells_nothing_has_no_swift() {
    let root = repo("[package.metadata.linterna]\nservices = []\n");
    let (dir, _) = write_spec(&root, "shop", None).unwrap();
    let yml = fs::read_to_string(dir.join("project.yml")).unwrap();
    assert!(!yml.contains("LinternaServices"));
    assert!(yml.contains("    scheme: {}\n"));
    assert!(!dir.join("LinternaServices").exists());
}
