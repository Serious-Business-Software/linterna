use build_android::Android;
use builders::{Builder, conformance};
use devtools::models3d_pack::MODEL_STAGE_RUSTFLAGS;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::Command;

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

const GRADLEW_ENV: &str = r#"#!/bin/sh
{
    printf 'STAGE=%s\n' "${LINTERNA_MODEL_STAGE:-<unset>}"
    printf 'RF=%s\n' "${LINTERNA_RUSTFLAGS:-<unset>}"
} > env.txt
mkdir -p app/build/outputs/bundle/release
echo bundle > app/build/outputs/bundle/release/app-release.aab
"#;

#[test]
fn android_builder_stages_mobile_etc2_only_when_models_exist() {
    if !cfg!(unix) {
        return;
    }
    if std::env::var_os("BUILD_ANDROID_STAGE_INNER").is_none() {
        let sdk =
            std::env::temp_dir().join(format!("build-android-stage-sdk-{}", std::process::id()));
        std::fs::create_dir_all(sdk.join("ndk/27.0.1")).unwrap();
        let run = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "android_builder_stages_mobile_etc2_only_when_models_exist",
                "--nocapture",
            ])
            .env("ANDROID_HOME", &sdk)
            .env("BUILD_ANDROID_STAGE_INNER", "1")
            .env_remove("LINTERNA_MODEL_STAGE")
            .env_remove("LINTERNA_RUSTFLAGS")
            .output()
            .unwrap();
        let _ = std::fs::remove_dir_all(&sdk);
        let text = String::from_utf8_lossy(&run.stdout) + String::from_utf8_lossy(&run.stderr);
        assert!(run.status.success(), "{text}");
        return;
    }

    let dir: PathBuf =
        std::env::temp_dir().join(format!("build-android-stage-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let game = conformance::sample_game(&dir).unwrap();
    let release = game.release(false).unwrap();
    Android.prepare(&game, &release).unwrap();
    let project = game.root.join("android/CoinRush");
    let gradlew = project.join("gradlew");
    std::fs::write(&gradlew, GRADLEW_ENV).unwrap();
    std::fs::set_permissions(&gradlew, std::fs::Permissions::from_mode(0o755)).unwrap();
    let out = game.root.join("out");
    std::fs::create_dir_all(&out).unwrap();

    Android.build(&game, &release, &out).unwrap();
    let env_2d = std::fs::read_to_string(project.join("env.txt")).unwrap();
    assert!(env_2d.contains("STAGE=<unset>\n"), "{env_2d}");
    assert!(env_2d.contains("RF=<unset>\n"), "{env_2d}");

    std::fs::create_dir_all(game.dir.join("art")).unwrap();
    std::fs::write(game.dir.join("art/prop.glb"), minimal_glb()).unwrap();
    std::fs::write(
        game.dir.join("assets.json"),
        r#"{ "models": { "prop": "art/prop.glb" } }"#,
    )
    .unwrap();
    Android.build(&game, &release, &out).unwrap();
    let env_3d = std::fs::read_to_string(project.join("env.txt")).unwrap();
    let stage = game
        .root
        .join("target/linterna-model-stage/mobile-etc2/coin_rush");
    assert!(stage.join("coin_rush/prop.l3d").is_file());
    assert!(
        env_3d.contains(&format!("STAGE={}\n", stage.display())),
        "{env_3d}"
    );
    assert!(env_3d.contains(MODEL_STAGE_RUSTFLAGS), "{env_3d}");
    assert!(!game.dir.join("packed/models").exists());
    let _ = std::fs::remove_dir_all(&game.root);
}
