//! The Android builder: it conforms, names what a machine lacks, and files the bundle under the release's version,
//! signed only when the game's untracked `signing.properties` is there.

use build_android::Android;
use builders::{Builder, GameInfo, Release, Signing, conformance};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

fn game() -> GameInfo {
    static CALLS: AtomicU32 = AtomicU32::new(0);
    let n = CALLS.fetch_add(1, Ordering::SeqCst);
    let dir: PathBuf =
        std::env::temp_dir().join(format!("build-android-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    conformance::sample_game(&dir).unwrap()
}

fn asks_for(game: &GameInfo, signed: bool, what: &str) -> bool {
    let release = game.release(signed).unwrap();
    let needs = Android.needs(game, &release);
    needs.iter().any(|n| n.what.contains(what))
}

#[test]
fn the_android_builder_conforms() {
    let game = game();
    conformance::check(&Android, &game).unwrap();
    let _ = std::fs::remove_dir_all(&game.root);
}

#[test]
fn signing_is_asked_for_only_when_the_release_is_signed_and_it_is_missing() {
    let game = game();
    assert!(asks_for(&game, true, "signing.properties"));
    assert!(!asks_for(&game, false, "signing.properties"));
    let project = game.root.join("android/CoinRush");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join("signing.properties"), "keyPassword=hunter2\n").unwrap();
    assert!(!asks_for(&game, true, "signing.properties"));
    let release = game.release(true).unwrap();
    let needs = format!("{:?}", Android.needs(&game, &release));
    assert!(!needs.contains("hunter2"), "a password was printed");
    let _ = std::fs::remove_dir_all(&game.root);
}

/// Runs the test called `name` again in a process of its own, with a stand-in Android SDK that has an NDK.
#[cfg(unix)]
fn with_sdk(name: &str) {
    let sdk = std::env::temp_dir().join(format!("build-android-sdk-{name}-{}", std::process::id()));
    std::fs::create_dir_all(sdk.join("ndk/27.0.1")).unwrap();
    let run = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", name, "--nocapture"])
        .env("ANDROID_HOME", &sdk)
        .env("BUILD_ANDROID_INNER", "1")
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&sdk);
    let text = String::from_utf8_lossy(&run.stdout) + String::from_utf8_lossy(&run.stderr);
    assert!(run.status.success(), "{text}");
}

/// A `gradlew` that stands in for Gradle: it writes a bundle where Gradle does and logs its arguments.
const GRADLEW: &str = "#!/bin/sh\necho \"$@\" > args.txt\nmkdir -p app/build/outputs/bundle/release\n\
    echo bundle > app/build/outputs/bundle/release/app-release.aab\n";

#[cfg(unix)]
#[test]
fn a_bundle_is_filed_under_its_version_and_says_whether_it_is_signed() {
    use std::os::unix::fs::PermissionsExt;
    if std::env::var_os("BUILD_ANDROID_INNER").is_none() {
        return with_sdk("a_bundle_is_filed_under_its_version_and_says_whether_it_is_signed");
    }
    let game = game();
    let release: Release = game.release(false).unwrap();
    assert!(!asks_for(&game, false, "SDK") && !asks_for(&game, false, "NDK"));
    Android.prepare(&game, &release).unwrap();
    let project = game.root.join("android/CoinRush");
    let gradlew = project.join("gradlew");
    std::fs::write(&gradlew, GRADLEW).unwrap();
    std::fs::set_permissions(&gradlew, std::fs::Permissions::from_mode(0o755)).unwrap();
    let out = game.root.join("out");
    std::fs::create_dir_all(&out).unwrap();
    let made = Android.build(&game, &release, &out).unwrap();
    assert_eq!(made.len(), 1);
    assert_eq!(made[0].path, PathBuf::from("CoinRush-1.0.0-1.aab"));
    assert_eq!(made[0].signing, Signing::Unsigned);
    assert!(out.join(&made[0].path).is_file());
    let args = std::fs::read_to_string(project.join("args.txt")).unwrap();
    assert!(args.starts_with("bundleRelease "), "{args}");

    std::fs::write(project.join("signing.properties"), "keyAlias=upload\n").unwrap();
    let signed = game.release(true).unwrap();
    let made = Android.build(&game, &signed, &out).unwrap();
    assert_eq!(made[0].signing, Signing::Signed);
    let _ = std::fs::remove_dir_all(&game.root);
}
