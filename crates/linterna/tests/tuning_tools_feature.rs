#[test]
fn tuning_tools_stay_opt_in_and_keep_headless_builds_headless() {
    // Cargo exposes the feature edges without resolving or downloading any dependencies.
    let output = std::process::Command::new(env!("CARGO"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args([
            "metadata",
            "--locked",
            "--offline",
            "--no-deps",
            "--format-version",
            "1",
        ])
        .output()
        .expect("run cargo metadata");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let metadata: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let facade = metadata["packages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|package| package["name"] == "linterna")
        .unwrap();
    let features = &facade["features"];
    assert_eq!(
        features["tuning-tools"],
        serde_json::json!(["runtime?/tuning-tools"])
    );
    assert!(
        !features["default"]
            .as_array()
            .unwrap()
            .iter()
            .any(|feature| feature == "tuning-tools")
    );
}
