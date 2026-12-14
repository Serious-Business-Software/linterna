//! Fixture tests for `devtools::android` and `devtools::android_gradle`: verifies version metadata,
//! application IDs, orientation, 16 KB page alignment, R8/ProGuard rules, signing template, `bump_version_code`,
//! and generated Gradle + `cdylib` wrapper files.

use devtools::android::{
    AndroidVersion, android_application_id, application_id_from_metadata, bump_version_code,
    validate_application_id,
};
use devtools::android_gradle::write_project;
use devtools::ios::Orientation;
use std::path::{Path, PathBuf};

fn repo(tag: &str, manifest_extra: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "xtask-android-fixture-{tag}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("crates/tg_game/src")).unwrap();
    std::fs::create_dir_all(dir.join("crates/linterna/src")).unwrap();
    std::fs::write(dir.join("crates/tg_game/src/lib.rs"), "pub fn play() {}\n").unwrap();
    std::fs::write(
        dir.join("crates/tg_game/Cargo.toml"),
        format!(
            "[package]\nname = \"tg_game\"\nversion = \"1.4.0\"\nedition = \"2024\"\n\n\
             [features]\nwindow = []\n\n{manifest_extra}"
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("crates/linterna/Cargo.toml"),
        "[package]\nname = \"linterna\"\nversion = \"0.7.0\"\nedition = \"2024\"\n",
    )
    .unwrap();
    std::fs::write(dir.join("crates/linterna/src/lib.rs"), "").unwrap();
    std::fs::write(
        dir.join("Cargo.toml"),
        "[workspace]\nmembers = [\"crates/*\"]\nresolver = \"3\"\n",
    )
    .unwrap();
    dir
}

fn read(dir: &Path, file: &str) -> String {
    std::fs::read_to_string(dir.join(file)).unwrap_or_else(|e| panic!("{file}: {e}"))
}

#[test]
fn android_version_and_application_id_follow_package_metadata() {
    let root = repo(
        "meta",
        "[package.metadata.linterna]\norientation = \"portrait\"\nandroid_version_code = 7\n",
    );
    assert_eq!(
        Orientation::of_package(&root, "tg_game").unwrap(),
        Orientation::Portrait
    );
    assert_eq!(
        AndroidVersion::of_package(&root, "tg_game").unwrap(),
        AndroidVersion {
            name: "1.4.0".into(),
            code: 7,
        }
    );
    assert_eq!(
        android_application_id("tg_game"),
        "dev.seriousbusiness.tg_game"
    );
    assert_eq!(
        android_application_id("coin-rush"),
        "dev.seriousbusiness.coin_rush"
    );
    assert!(validate_application_id("com.example.my_game").is_ok());
    assert!(validate_application_id("single").is_err());
    assert!(validate_application_id("com.1bad.app").is_err());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn android_metadata_rejects_invalid_version_code_or_app_id() {
    let metadata = serde_json::json!({
        "packages": [
            {"name": "plain", "version": "0.4.0", "metadata": null},
            {"name": "zero", "version": "1.0.0", "metadata": {"linterna": {"android_version_code": 0}}},
            {"name": "bad_id", "version": "1.0.0", "metadata": {"linterna": {"android_application_id": "invalid"}}},
            {"name": "custom", "version": "1.0.0", "metadata": {"linterna": {"android_application_id": "com.studio.custom_game"}}},
        ]
    });
    assert_eq!(
        AndroidVersion::from_metadata(&metadata, "plain").unwrap(),
        AndroidVersion {
            name: "0.4.0".into(),
            code: 1,
        }
    );
    assert!(AndroidVersion::from_metadata(&metadata, "zero").is_err());
    assert!(application_id_from_metadata(&metadata, "bad_id").is_err());
    assert_eq!(
        application_id_from_metadata(&metadata, "custom").unwrap(),
        "com.studio.custom_game"
    );
}

#[test]
fn generated_gradle_project_has_play_store_config_and_16kb_alignment() {
    let root = repo(
        "project",
        "[package.metadata.linterna]\norientation = \"portrait\"\nandroid_version_code = 7\nandroid_application_id = \"com.studio.tg_game\"\n",
    );
    let dir = write_project(&root, "tg_game", None).unwrap();
    assert_eq!(dir, root.join("android/TgGame"));

    let app_gradle = read(&dir, "app/build.gradle.kts");
    for expected in [
        "namespace = \"com.studio.tg_game\"",
        "applicationId = \"com.studio.tg_game\"",
        "compileSdk = 36",
        "minSdk = 26",
        "targetSdk = 36",
        "versionCode = 7",
        "versionName = \"1.4.0\"",
        "isMinifyEnabled = true",
        "isShrinkResources = true",
        "useLegacyPackaging = false",
        "androidx.games:games-activity:4.4.0",
    ] {
        assert!(
            app_gradle.contains(expected),
            "missing {expected:?} in app/build.gradle.kts"
        );
    }

    let manifest = read(&dir, "app/src/main/AndroidManifest.xml");
    assert!(manifest.contains("android:screenOrientation=\"sensorPortrait\""));
    assert!(manifest.contains("android:resizeableActivity=\"true\""));
    assert!(manifest.contains("android:value=\"linterna_game\""));

    let activity = read(
        &dir,
        "app/src/main/kotlin/com/studio/tg_game/MainActivity.kt",
    );
    assert!(activity.contains("package com.studio.tg_game"));
    assert!(activity.contains("class MainActivity : GameActivity()"));
    assert!(activity.contains("System.loadLibrary(\"linterna_game\")"));
    assert!(activity.contains("fun vibrate(amplitude: Int, durationMs: Int)"));
    // No native method is called before the Rust side registers them and calls onNativeReady.
    assert!(activity.contains("fun onNativeReady()"));
    for call in [
        "nativeSetInsets(",
        "nativeOnAudioEvent(",
        "nativeUpdatePad(",
        "nativeRemovePad(",
    ] {
        for (at, _) in activity.match_indices(call) {
            let line_start = activity[..at].rfind('\n').map_or(0, |i| i + 1);
            let line = &activity[line_start..at];
            let block = &activity[activity[..at].rfind("fun ").unwrap_or(0)..at];
            assert!(
                line.contains("external fun") || block.contains("nativeReady"),
                "{call} is called without checking nativeReady: {line}"
            );
        }
    }

    let build_sh = read(&dir, "build-rust.sh");
    assert!(build_sh.contains("max-page-size=16384"));

    let rust_toml = read(&dir, "rust/Cargo.toml");
    assert!(rust_toml.contains("[workspace]"));
    assert!(rust_toml.contains("crate-type = [\"cdylib\"]"));
    assert!(rust_toml.contains("features = [\"window\"]"));

    let rust_lib = read(&dir, "rust/src/lib.rs");
    // android-activity calls android_main with the Rust ABI.
    assert!(rust_lib.contains("pub fn android_main(app: linterna::android_native::AndroidApp)"));
    assert!(!rust_lib.contains("extern \"C\""));
    assert!(rust_lib.contains("tg_game::play"));

    let signing_example = read(&dir, "signing.properties.example");
    assert!(signing_example.contains("storeFile="));
    // The upload keystore lives outside the repository, and one put in the project is never committed.
    assert!(signing_example.contains("storeFile=/"));
    let gitignore = read(&dir, ".gitignore");
    assert!(gitignore.contains("*.keystore") && gitignore.contains("*.jks"));
    assert!(!dir.join("signing.properties").exists());

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn bump_version_code_increments_and_persists_in_manifest() {
    let root = repo("bump", "");
    assert_eq!(
        AndroidVersion::of_package(&root, "tg_game").unwrap().code,
        1
    );
    assert_eq!(bump_version_code(&root, "tg_game").unwrap(), 2);
    assert_eq!(
        AndroidVersion::of_package(&root, "tg_game").unwrap().code,
        2
    );
    assert_eq!(bump_version_code(&root, "tg_game").unwrap(), 3);
    assert_eq!(
        AndroidVersion::of_package(&root, "tg_game").unwrap().code,
        3
    );
    let _ = std::fs::remove_dir_all(&root);
}
