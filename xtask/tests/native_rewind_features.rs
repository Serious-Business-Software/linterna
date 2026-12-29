use serde_json::{Value, json};
use std::path::Path;
use std::process::Command;

#[test]
fn native_entry_points_can_opt_into_rewind() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    // Read Cargo's feature declarations without requiring cached app dependencies to test xtask.
    let output = Command::new(env!("CARGO"))
        .current_dir(root)
        .args([
            "metadata",
            "--offline",
            "--locked",
            "--no-deps",
            "--format-version",
            "1",
        ])
        .output()
        .expect("run cargo metadata");
    assert!(
        output.status.success(),
        "cargo metadata: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let metadata: Value = serde_json::from_slice(&output.stdout).unwrap();
    let packages = metadata["packages"].as_array().unwrap();

    for (package, runtime_feature) in [("app", "runtime/rewind"), ("linterna", "runtime?/rewind")] {
        let manifest = packages
            .iter()
            .find(|entry| entry["name"] == package)
            .unwrap();
        let features = &manifest["features"];
        // The facade's weak feature edge must leave its optional runtime out of simulation-only builds.
        assert_eq!(features["rewind"], json!([runtime_feature]), "{package}");
        assert!(
            !features["default"]
                .as_array()
                .unwrap()
                .iter()
                .any(|feature| feature == "rewind"),
            "{package} must keep rewind opt-in"
        );
    }
}
