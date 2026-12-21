//! What a builder's `needs` asks about the machine.

use builders::tools::{on_path, rust_target};
use std::path::Path;

#[test]
fn a_missing_rust_target_comes_with_the_command_that_adds_it() {
    let need = rust_target(Path::new("."), "sparc-unknown-nothing").unwrap();
    assert!(need.fix.contains("rustup target add sparc-unknown-nothing"));
}

#[test]
fn a_program_is_found_on_the_path_or_not_at_all() {
    assert!(on_path("cargo").is_some_and(|p| p.is_file()));
    assert!(on_path("no-such-program-here").is_none());
}
