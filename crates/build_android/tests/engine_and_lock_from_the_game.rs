//! The Android project compiles the game with the game's own engine and locked versions. A second copy of the engine,
//! even at the same commit, would hold its own Android app handle, and the game would close as it opens.

use build_android::Android;
use builders::{Builder, GameInfo};
use std::path::{Path, PathBuf};
use std::process::Command;

fn run(dir: &Path, program: &str, args: &[&str]) -> String {
    let made = Command::new(program)
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&made.stderr);
    assert!(made.status.success(), "{program} {args:?}: {errors}");
    String::from_utf8_lossy(&made.stdout).trim().to_string()
}

/// Commits everything in the engine's repository and returns the commit.
fn commit(engine: &Path) -> String {
    run(engine, "git", &["add", "."]);
    let who = ["-c", "user.name=t", "-c", "user.email=t@example.com"];
    let what = ["-c", "commit.gpgsign=false", "commit", "-q", "-m", "engine"];
    run(engine, "git", &[&who[..], &what[..]].concat());
    run(engine, "git", &["rev-parse", "HEAD"])
}

fn put(dir: &Path, file: &str, text: &str) {
    let path = dir.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// Runs the test called `name` again in a process of its own whose cargo home is `dir`, so the stand-in engine never
/// reaches the real one. Returns whether this is that process.
fn inner(name: &str, dir: &Path) -> bool {
    if std::env::var_os("BUILD_ANDROID_ENGINE").is_some() {
        return true;
    }
    let _ = std::fs::remove_dir_all(dir);
    std::fs::create_dir_all(dir).unwrap();
    let made = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", name, "--nocapture"])
        .env("CARGO_HOME", dir.join("cargo"))
        .env("BUILD_ANDROID_ENGINE", dir)
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(dir);
    let text = String::from_utf8_lossy(&made.stdout) + String::from_utf8_lossy(&made.stderr);
    assert!(made.status.success(), "{text}");
    false
}

#[test]
fn an_engine_from_git_is_the_same_one_at_the_games_locked_commit() {
    let name = "an_engine_from_git_is_the_same_one_at_the_games_locked_commit";
    let made = std::env::temp_dir().join(format!("build-android-engine-{}", std::process::id()));
    if !inner(name, &made) {
        return;
    }
    let dir = PathBuf::from(std::env::var_os("BUILD_ANDROID_ENGINE").unwrap());
    let engine = dir.join("engine");
    put(
        &engine,
        "Cargo.toml",
        "[package]\nname = \"linterna\"\nversion = \"1.0.0\"\nedition = \"2024\"\n\n[features]\nwindow = []\n",
    );
    put(&engine, "src/lib.rs", "");
    run(&engine, "git", &["init", "-q", "-b", "main"]);
    let first = commit(&engine);

    let root = dir.join("game");
    let url = format!("file://{}", engine.display());
    put(
        &root,
        "Cargo.toml",
        &format!(
            "[package]\nname = \"coin_rush\"\nversion = \"1.0.0\"\nedition = \"2024\"\n\n[dependencies]\n\
             linterna = {{ git = {url:?}, branch = \"main\" }}\n\n[workspace]\n"
        ),
    );
    put(&root, "src/lib.rs", "");
    run(&root, "cargo", &["generate-lockfile"]);

    let game = GameInfo::load(&root, "coin_rush").unwrap();
    let release = game.release(false).unwrap();
    Android.prepare(&game, &release).unwrap();
    let rust = root.join("android/CoinRush/rust");
    let manifest = std::fs::read_to_string(rust.join("Cargo.toml")).unwrap();
    let line = format!(
        "linterna = {{ git = {url:?}, branch = \"main\", default-features = false, features = [\"window\"] }}"
    );
    assert!(manifest.lines().any(|l| l == line), "{line}\n{manifest}");
    let lock = || std::fs::read_to_string(rust.join("Cargo.lock")).unwrap();
    assert_eq!(lock().matches("name = \"linterna\"").count(), 1);
    assert!(lock().contains(&first));
    assert!(lock().contains("name = \"linterna_game\""), "{}", lock());

    put(&engine, "src/lib.rs", "// Newer.\n");
    let second = commit(&engine);
    run(&root, "cargo", &["update"]);
    Android.prepare(&game, &release).unwrap();
    assert!(lock().contains(&second) && !lock().contains(&first));
}
