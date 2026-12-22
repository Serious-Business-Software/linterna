//! A purchase can hand back the transaction of the product already held, as a downgrade does (HS-14c). The buy
//! still has to end, or Buy and Restore stay blocked.
use devtools::ios_xcode::write_spec;
use std::fs;
use std::sync::atomic::{AtomicU32, Ordering};

/// The services framework's Swift, as a game that sells gets it.
fn swift() -> String {
    static CALLS: AtomicU32 = AtomicU32::new(0);
    let n = CALLS.fetch_add(1, Ordering::SeqCst);
    let root = std::env::temp_dir().join(format!("ios_store_downgrade-{}-{n}", std::process::id()));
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
fn a_purchase_that_returns_another_product_ends_as_pending() {
    let swift = swift();
    let success = swift
        .split("case .success(.verified(let transaction)):")
        .nth(1)
        .unwrap();
    let success = success.split("case .userCancelled").next().unwrap();
    assert!(success.contains("bought(transaction)"), "{success}");
    assert!(
        success.contains("if transaction.productID != id { ended(id, \"pending\") }"),
        "{success}"
    );
}
