/// The dependency build happens on the container's own disk (`/work`) and the cache lives on the Modal Volume
/// (`/cache`), a different filesystem, so moving the build into the cache with a rename fails with EXDEV
/// ("Invalid cross-device link") and every cold gate run errors. The builder must copy across instead, and only
/// rename within the Volume (temporary directory to its final name).
#[test]
fn the_dependency_cache_is_copied_onto_the_volume_not_renamed_across_devices() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("modal/gate.py");
    let gate_py = std::fs::read_to_string(&path).expect("xtask/modal/gate.py is readable");
    let builder = gate_py.as_str();
    assert!(
        !builder.contains("os.rename(target"),
        "the build directory on /work is renamed onto the /cache Volume"
    );
    assert!(
        builder.contains(
            r#"run("cp", "-R", "--preserve=mode,timestamps", f"{target}/.", str(tmp / "target"))"#
        ),
        "the build is not copied onto the Volume without hard links"
    );
}

/// Every cold build that fails after creating its temporary directory on the Volume used to leave that directory
/// behind (42 failed gates left 42), and the Volume is shared by every later gate. A failed publish removes its own
/// copy, and each build first sweeps copies that a killed container left over an hour ago.
#[test]
fn failed_dependency_cache_builds_leave_nothing_on_the_volume() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("modal/gate.py");
    let gate_py = std::fs::read_to_string(&path).expect("xtask/modal/gate.py is readable");
    assert!(
        gate_py.contains("    except BaseException:\n        # A failed publish must not leave a half-built copy on the Volume.\n        shutil.rmtree(tmp, ignore_errors=True)"),
        "a failed publish does not remove its temporary copy"
    );
    assert!(
        gate_py.contains("    sweep_stale_dep_builds()\n    build = WORK / \"depbuild\""),
        "a cold build does not sweep stale temporary copies first"
    );
    assert!(
        gate_py.contains("for stale in CACHE.glob(\".deps-*\"):"),
        "the sweep does not look at the temporary copies"
    );
}

/// The Volume refuses hard links (probed: `cp -a` fails with "cannot create hard link ... Operation not permitted")
/// and allows 500,000 files, so the copy must not preserve links and old caches must be pruned.
#[test]
fn the_volume_copy_drops_hard_links_and_old_caches_are_pruned() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("modal/gate.py");
    let gate_py = std::fs::read_to_string(&path).expect("xtask/modal/gate.py is readable");
    assert!(
        !gate_py.contains(r#"run("cp", "-a", f"{target}/.""#),
        "the build is copied onto the Volume with cp -a, which keeps hard links"
    );
    assert!(
        gate_py.contains("    prune_dep_caches(keep=3)\n    cache.commit()"),
        "publishing a cache does not prune old ones"
    );
}
