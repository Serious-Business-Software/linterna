use build_linux::{Linux, Tools};
use builders::{Builder, GameInfo, conformance};
use devtools::models3d_pack::MODEL_STAGE_RUSTFLAGS;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

fn unique_dir() -> PathBuf {
    static CALLS: AtomicU32 = AtomicU32::new(0);
    let n = CALLS.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("build-linux-stage-{}-{n}", std::process::id()));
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

fn always_ok(_: &Path, _: &str) -> bool {
    true
}

fn run_build(game: &GameInfo) -> String {
    let tools_dir = game.root.join("target/tools");
    let cargo = script(
        &tools_dir,
        "cargo",
        r#"#!/bin/sh
here=$(dirname "$0")
{
    printf 'STAGE=%s\n' "${LINTERNA_MODEL_STAGE:-<unset>}"
    printf 'RF=%s\n' "${CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS:-<unset>}"
    printf 'RUSTFLAGS=%s\n' "${RUSTFLAGS:-<unset>}"
    printf 'ARGS=%s\n' "$*"
} > "$here/env.txt"
mkdir -p target/x86_64-unknown-linux-gnu/release
echo elf > target/x86_64-unknown-linux-gnu/release/coin_rush
"#,
    );
    let linux = Linux::with_tools(Tools {
        host_os: "linux",
        host_arch: "x86_64",
        cargo,
        zig: tools_dir.join("missing-zig"),
        cargo_zigbuild: tools_dir.join("missing-zigbuild"),
        pkg_config: Some(script(&tools_dir, "pkg-config", "#!/bin/sh\nexit 0\n")),
        target_installed: Some(always_ok),
    });
    let out = game.root.join("out");
    std::fs::create_dir_all(&out).unwrap();
    linux
        .build(game, &game.release(false).unwrap(), &out)
        .unwrap();
    std::fs::read_to_string(tools_dir.join("env.txt")).unwrap()
}

#[test]
fn linux_builder_stages_desktop_bc_only_when_models_exist() {
    if !cfg!(unix) {
        return;
    }
    if std::env::var_os("BUILD_STAGE_INNER").is_none() {
        for flags in ["", "--cfg own_flag"] {
            let mut run = Command::new(std::env::current_exe().unwrap());
            run.args([
                "--exact",
                "linux_builder_stages_desktop_bc_only_when_models_exist",
            ])
            .args(["--nocapture"])
            .env("BUILD_STAGE_INNER", "1")
            .env_remove("CARGO_ENCODED_RUSTFLAGS")
            .env_remove("RUSTFLAGS");
            if !flags.is_empty() {
                run.env("RUSTFLAGS", flags);
            }
            let out = run.output().unwrap();
            let text = String::from_utf8_lossy(&out.stdout) + String::from_utf8_lossy(&out.stderr);
            assert!(out.status.success(), "RUSTFLAGS {flags:?}: {text}");
        }
        return;
    }
    let own = std::env::var("RUSTFLAGS").ok();
    let dir = unique_dir();
    let game = conformance::sample_game(&dir).unwrap();
    let env_2d = run_build(&game);
    assert!(env_2d.contains("STAGE=<unset>\n"), "{env_2d}");
    assert!(!env_2d.contains("linterna_model_stage"), "{env_2d}");
    assert!(!env_2d.contains("--config"), "{env_2d}");

    std::fs::create_dir_all(game.dir.join("art")).unwrap();
    std::fs::write(game.dir.join("art/prop.glb"), minimal_glb()).unwrap();
    std::fs::write(
        game.dir.join("assets.json"),
        r#"{ "models": { "prop": "art/prop.glb" } }"#,
    )
    .unwrap();
    let env_3d = run_build(&game);
    let stage = game
        .root
        .join("target/linterna-model-stage/desktop-bc/coin_rush");
    assert!(stage.join("coin_rush/prop.l3d").is_file());
    assert!(
        env_3d.contains(&format!("STAGE={}\n", stage.display())),
        "{env_3d}"
    );
    let config = stage.join("cargo.toml");
    let text = std::fs::read_to_string(&config).unwrap();
    assert!(text.contains("\"linterna_model_stage\""), "{text}");
    let arg = format!("--config {}", config.display());
    assert!(env_3d.contains(&arg), "{env_3d}");
    // RUSTFLAGS makes cargo ignore every other source of flags, so ours join it.
    let want = own.map_or("RUSTFLAGS=<unset>\n".to_owned(), |own| {
        format!("RUSTFLAGS={own} {MODEL_STAGE_RUSTFLAGS}\n")
    });
    assert!(env_3d.contains(&want), "{env_3d}");
    assert!(!game.dir.join("packed/models").exists());
    let _ = std::fs::remove_dir_all(&game.root);
}
