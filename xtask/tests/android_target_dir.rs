//! A generated Android project packages the library cargo just built, wherever the person's own cargo settings put
//! build output (AT-1). A stand-in for cargo writes the library where the real one would.

use devtools::android_gradle::write_project;
use std::path::Path;
use std::process::Command;

const CARGO: &str = r#"#!/bin/bash
out="$CARGO_TARGET_DIR"
while [ $# -gt 0 ]; do
    case "$1" in
        --target-dir) out="$2"; shift ;;
        --target) triple="$2"; shift ;;
    esac
    shift
done
mkdir -p "$out/$triple/debug"
echo "$triple" > "$out/$triple/debug/liblinterna_game.so"
"#;

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

#[test]
fn the_library_is_found_when_cargo_has_another_target_folder() {
    let root = std::env::temp_dir().join(format!("linterna-android-target-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    for (file, text) in [
        (
            "Cargo.toml",
            "[workspace]\nmembers = [\"crates/*\"]\nresolver = \"3\"\n",
        ),
        (
            "crates/tg_game/Cargo.toml",
            "[package]\nname = \"tg_game\"\nversion = \"1.0.0\"\nedition = \"2024\"\n\n[features]\nwindow = []\n",
        ),
        ("crates/tg_game/src/lib.rs", "pub fn play() {}\n"),
        (
            "crates/linterna/Cargo.toml",
            "[package]\nname = \"linterna\"\nversion = \"0.7.0\"\nedition = \"2024\"\n",
        ),
        ("crates/linterna/src/lib.rs", ""),
        ("home/.cargo/bin/cargo", CARGO),
        ("ndk/toolchains/llvm/prebuilt/linux-x86_64/bin/README", ""),
    ] {
        write(&root.join(file), text);
    }
    let cargo = root.join("home/.cargo/bin/cargo");
    assert!(
        Command::new("chmod")
            .arg("+x")
            .arg(&cargo)
            .status()
            .unwrap()
            .success()
    );

    let project = write_project(&root, "tg_game", None).unwrap();
    let run = Command::new("bash")
        .arg(project.join("build-rust.sh"))
        .args(["debug", "arm64-v8a,x86_64"])
        .env("HOME", root.join("home"))
        .env("ANDROID_NDK_HOME", root.join("ndk"))
        .env("CARGO_TARGET_DIR", root.join("elsewhere"))
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    for (abi, triple) in [
        ("arm64-v8a", "aarch64-linux-android"),
        ("x86_64", "x86_64-linux-android"),
    ] {
        let library = project.join(format!("app/src/main/jniLibs/{abi}/liblinterna_game.so"));
        assert_eq!(std::fs::read_to_string(library).unwrap().trim(), triple);
    }
    std::fs::remove_dir_all(&root).unwrap();
}
