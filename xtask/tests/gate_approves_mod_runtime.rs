//! Mods and runtime content step MD-1: the `content` crate hashes packs with `sha2` (RustCrypto, MIT OR Apache-2.0)
//! and the `mods` crate runs WebAssembly mods with `wasmi` (a pure-Rust interpreter, MIT OR Apache-2.0), pinned to one
//! version, reads module sections with `wasmparser` (Bytecode Alliance, the same licenses as `wat`, pinned to the version `wasmi` uses), with `wat` (Bytecode Alliance, Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT) to write test mods
//! in the text format (contract decisions 1 and 3). All four must pass the approved-dependency check.

mod support;

use support::TempRepo;
use xtask::gate::checks::static_checks::unapproved_dependencies;

#[test]
fn wasmi_wasmparser_sha2_and_wat_are_approved_dependencies() {
    let repo = TempRepo::new();
    repo.commit(&[
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"content\", \"mods\"]\nresolver = \"3\"\n",
        ),
        (
            "content/Cargo.toml",
            "[package]\nname = \"content\"\nversion = \"0.1.0\"\nedition = \"2024\"\n[dependencies]\nsha2 = { version = \"0.11\", default-features = false }\n",
        ),
        ("content/src/lib.rs", ""),
        (
            "mods/Cargo.toml",
            "[package]\nname = \"mods\"\nversion = \"0.1.0\"\nedition = \"2024\"\n[dependencies]\nwasmi = { version = \"=2.0.6\", default-features = false, features = [\"std\", \"validate\"] }\nwasmparser = { version = \"=0.228.0\", default-features = false, features = [\"std\"] }\n[dev-dependencies]\nwat = \"1\"\n",
        ),
        ("mods/src/lib.rs", ""),
    ]);
    let bad = unapproved_dependencies(&repo.path).unwrap();
    assert!(bad.is_empty(), "{bad:?}");
}
