//! MD-12, conformance test 17 (`runtime_identity`): the runtime name replays and saves record matches the mods
//! crate, and `Cargo.lock` holds exactly the interpreter it names (mods and runtime content contract, rules 12
//! and 23).

/// The lines of the `Cargo.lock` package entry named `name` at `version`.
fn entry(lock: &str, name: &str, version: &str) -> Option<String> {
    let head = format!("[[package]]\nname = \"{name}\"\nversion = \"{version}\"\n");
    let start = lock.find(&head)?;
    let rest = &lock[start + head.len()..];
    Some(rest[..rest.find("\n\n").unwrap_or(rest.len())].to_string())
}

#[test]
fn the_runtime_names_the_locked_interpreter() {
    assert_eq!(mods::RUNTIME, content::MODS_RUNTIME);
    assert!(mods::RUNTIME.contains("wasmi2.0.6"));
    let lock =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../Cargo.lock")).unwrap();
    let wasmi = entry(&lock, "wasmi", "2.0.6").expect("Cargo.lock locks wasmi 2.0.6");
    for dependency in [
        "\"wasmi_collections\"",
        "\"wasmi_core\"",
        "\"wasmi_ir\"",
        "\"wasmparser 0.228.0\"",
    ] {
        assert!(
            wasmi.contains(dependency),
            "wasmi's entry lists {dependency}: {wasmi}"
        );
    }
    for name in ["wasmi_collections", "wasmi_core", "wasmi_ir"] {
        assert!(
            entry(&lock, name, "2.0.6").is_some(),
            "Cargo.lock locks {name} 2.0.6"
        );
        assert_eq!(
            lock.matches(&format!("name = \"{name}\"\n")).count(),
            1,
            "one {name} only"
        );
    }
    assert!(entry(&lock, "wasmparser", "0.228.0").is_some());
}
