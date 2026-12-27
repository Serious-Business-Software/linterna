use build_apple::{Ios, Mac, Tools};
use builders::{Builder, GameInfo, conformance};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

fn unique_dir(tag: &str) -> PathBuf {
    static CALLS: AtomicU32 = AtomicU32::new(0);
    let n = CALLS.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "build-apple-stage-{tag}-{}-{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn minimal_glb() -> Vec<u8> {
    let mut bin = Vec::new();
    for v in [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
        bin.extend_from_slice(&v.to_le_bytes());
    }
    for i in [0u16, 1, 2] {
        bin.extend_from_slice(&i.to_le_bytes());
    }
    while !bin.len().is_multiple_of(4) {
        bin.push(0);
    }
    let json = format!(
        r#"{{"asset":{{"version":"2.0"}},"buffers":[{{"byteLength":{}}}],"bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":36}},{{"buffer":0,"byteOffset":36,"byteLength":6}}],"accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[0,0,0],"max":[1,1,0]}},{{"bufferView":1,"componentType":5123,"count":3,"type":"SCALAR"}}],"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}},"indices":1}}]}}],"nodes":[{{"name":"prop","mesh":0}}],"scenes":[{{"nodes":[0]}}],"scene":0}}"#,
        bin.len()
    );
    let mut json_bytes = json.into_bytes();
    while !json_bytes.len().is_multiple_of(4) {
        json_bytes.push(b' ');
    }
    let total = 12 + 8 + json_bytes.len() + 8 + bin.len();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(&0x4654_6C67u32.to_le_bytes());
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x4E4F_534Au32.to_le_bytes());
    out.extend_from_slice(&json_bytes);
    out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x004E_4942u32.to_le_bytes());
    out.extend_from_slice(&bin);
    out
}

fn script(dir: &Path, name: &str, text: &str) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, text).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

const XCODEBUILD_LOG_ENV: &str = r#"#!/bin/sh
here=$(dirname "$0")
{
    printf 'STAGE=%s\n' "${LINTERNA_MODEL_STAGE:-<unset>}"
} > "$here/env.txt"
while [ $# -gt 0 ]; do
    case "$1" in
        -archivePath) archive=$2 ;;
    esac
    shift
done
mkdir -p "$archive"
"#;

fn tools_for(game: &GameInfo) -> Tools {
    let dir = game.root.join("target/tools");
    Tools {
        mac: true,
        xcodebuild: script(&dir, "xcodebuild", XCODEBUILD_LOG_ENV),
        xcodegen: script(&dir, "xcodegen", "#!/bin/sh\nexit 0\n"),
        ditto: script(&dir, "ditto", "#!/bin/sh\nexit 0\n"),
    }
}

fn add_model(game: &GameInfo) {
    std::fs::create_dir_all(game.dir.join("art")).unwrap();
    std::fs::write(game.dir.join("art/prop.glb"), minimal_glb()).unwrap();
    std::fs::write(
        game.dir.join("assets.json"),
        r#"{ "models": { "prop": "art/prop.glb" } }"#,
    )
    .unwrap();
}

#[test]
fn mac_and_ios_builders_stage_models_and_forward_env_through_build_scripts() {
    if !cfg!(unix) {
        return;
    }
    let dir = unique_dir("3d");
    let game = conformance::sample_game(&dir).unwrap();
    add_model(&game);
    let release = game.release(false).unwrap();
    let out = game.root.join("out");
    std::fs::create_dir_all(&out).unwrap();

    let mac = Mac::with_tools(tools_for(&game));
    mac.prepare(&game, &release).unwrap();
    mac.build(&game, &release, &out).unwrap();
    let mac_env = std::fs::read_to_string(game.root.join("target/tools/env.txt")).unwrap();
    let mac_stage = game
        .root
        .join("target/linterna-model-stage/desktop-bc/coin_rush");
    assert!(mac_stage.join("coin_rush/prop.l3d").is_file());
    assert!(mac_env.contains(&format!("STAGE={}\n", mac_stage.display())));
    assert!(mac_stage.join("cargo.toml").is_file());
    assert!(!game.dir.join("packed/models").exists());

    let ios = Ios::with_tools(tools_for(&game));
    ios.prepare(&game, &release).unwrap();
    ios.build(&game, &release, &out).unwrap();
    let ios_env = std::fs::read_to_string(game.root.join("target/tools/env.txt")).unwrap();
    let ios_stage = game
        .root
        .join("target/linterna-model-stage/mobile-etc2/coin_rush");
    assert!(ios_stage.join("coin_rush/prop.l3d").is_file());
    assert!(ios_env.contains(&format!("STAGE={}\n", ios_stage.display())));
    assert!(ios_stage.join("cargo.toml").is_file());

    let fake_home = game.root.join("fake-home");
    let cargo_bin = fake_home.join(".cargo/bin");
    let cargo_log = game.root.join("cargo-env.log");
    script(
        &cargo_bin,
        "cargo",
        &format!(
            "#!/bin/sh\nprintf '%s|' \"${{LINTERNA_MODEL_STAGE:-<unset>}}\" \"$@\" >> \"{0}\"\necho >> \"{0}\"\n",
            cargo_log.display()
        ),
    );
    let stage_with_space = game.root.join("stage dir");
    std::fs::create_dir_all(&stage_with_space).unwrap();
    let ios_proj = game.root.join("ios/CoinRush");
    let exec_dir = game.root.join("fake-exec");
    std::fs::create_dir_all(game.root.join("target/aarch64-apple-ios/release")).unwrap();
    std::fs::write(
        game.root.join("target/aarch64-apple-ios/release/coin_rush"),
        b"bin",
    )
    .unwrap();
    let st = Command::new("/bin/sh")
        .arg(ios_proj.join("build-rust.sh"))
        .env("HOME", &fake_home)
        .env("SRCROOT", &ios_proj)
        .env("PLATFORM_NAME", "iphoneos")
        .env("CONFIGURATION", "Release")
        .env("DEVELOPER_DIR", "/dev/null")
        .env("IPHONEOS_DEPLOYMENT_TARGET", "16.0")
        .env("TARGET_BUILD_DIR", &exec_dir)
        .env("CONTENTS_FOLDER_PATH", "CoinRush.app")
        .env("EXECUTABLE_PATH", "CoinRush.app/coin_rush")
        .env_remove("LINTERNA_MODEL_STAGE")
        .status()
        .unwrap();
    assert!(st.success());
    let st = Command::new("/bin/sh")
        .arg(ios_proj.join("build-rust.sh"))
        .env("HOME", &fake_home)
        .env("SRCROOT", &ios_proj)
        .env("PLATFORM_NAME", "iphoneos")
        .env("CONFIGURATION", "Release")
        .env("DEVELOPER_DIR", "/dev/null")
        .env("IPHONEOS_DEPLOYMENT_TARGET", "16.0")
        .env("TARGET_BUILD_DIR", &exec_dir)
        .env("CONTENTS_FOLDER_PATH", "CoinRush.app")
        .env("EXECUTABLE_PATH", "CoinRush.app/coin_rush")
        .env("LINTERNA_MODEL_STAGE", &stage_with_space)
        .status()
        .unwrap();
    assert!(st.success());
    let log = std::fs::read_to_string(&cargo_log).unwrap();
    let lines: Vec<&str> = log.lines().collect();
    assert_eq!(lines.len(), 2, "{log}");
    let build = "build|--locked|-p|coin_rush|--bin|coin_rush|--target|aarch64-apple-ios|--release|";
    assert_eq!(lines[0], format!("<unset>|{build}"));
    let stage = stage_with_space.display();
    assert_eq!(
        lines[1],
        format!("{stage}|{build}--config|{stage}/cargo.toml|")
    );

    // The Mac's script builds for both kinds of chip.
    let mac_proj = game.root.join("mac/CoinRush");
    let st = Command::new("/bin/sh")
        .arg(mac_proj.join("build-rust.sh"))
        .env("HOME", &fake_home)
        .env("SRCROOT", &mac_proj)
        .env("CONFIGURATION", "Release")
        .env("DEVELOPER_DIR", "/dev/null")
        .env("MACOSX_DEPLOYMENT_TARGET", "12.0")
        .env("TARGET_BUILD_DIR", &exec_dir)
        .env("EXECUTABLE_FOLDER_PATH", "CoinRush.app")
        .env("EXECUTABLE_PATH", "CoinRush.app/coin_rush")
        .env("LINTERNA_MODEL_STAGE", &stage_with_space)
        .output()
        .unwrap();
    let log = std::fs::read_to_string(&cargo_log).unwrap();
    let staged = log.lines().skip(2).collect::<Vec<_>>();
    // It stops at lipo, which has no real programs to join.
    let err = String::from_utf8_lossy(&st.stderr);
    assert_eq!(staged.len(), 2, "{log}{err}");
    for line in staged {
        assert!(line.starts_with(&format!("{stage}|build|")), "{line}");
        assert!(
            line.ends_with(&format!("--config|{stage}/cargo.toml|")),
            "{line}"
        );
    }
    let _ = std::fs::remove_dir_all(&game.root);
}
