//! Builds a small workspace with cargo, as a release does, and looks at which models and compiler flags it got.

use devtools::model_stage::{ModelStage, stage_command};
use devtools::models3d_pack::{L3d2Profile, PackedModel, models_table};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

struct Dir(PathBuf);
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn put(root: &Path, file: &str, bytes: impl AsRef<[u8]>) {
    let path = root.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

fn triangle_glb() -> Vec<u8> {
    let mut bin = Vec::new();
    for v in [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
        bin.extend_from_slice(&v.to_le_bytes());
    }
    bin.extend_from_slice(&[0, 0, 1, 0, 2, 0, 0, 0]);
    let mut json = r#"{"asset":{"version":"2.0"},"buffers":[{"byteLength":44}],"bufferViews":[{"buffer":0,"byteOffset":0,"byteLength":36},{"buffer":0,"byteOffset":36,"byteLength":6}],"accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[0,0,0],"max":[1,1,0]},{"bufferView":1,"componentType":5123,"count":3,"type":"SCALAR"}],"meshes":[{"primitives":[{"attributes":{"POSITION":0},"indices":1}]}],"nodes":[{"name":"prop","mesh":0}],"scenes":[{"nodes":[0]}],"scene":0}"#.as_bytes().to_vec();
    while !json.len().is_multiple_of(4) {
        json.push(b' ');
    }
    let mut out = b"glTF".to_vec();
    let total = 28 + json.len() + bin.len();
    for w in [2, total as u32, json.len() as u32, 0x4E4F_534A] {
        out.extend_from_slice(&w.to_le_bytes());
    }
    out.extend_from_slice(&json);
    for w in [bin.len() as u32, 0x004E_4942] {
        out.extend_from_slice(&w.to_le_bytes());
    }
    out.extend_from_slice(&bin);
    out
}

/// A game with a model, `prop`, and a crate it uses with one of its own, `shelf`. The game prints the profile byte of
/// each model it holds, then its flags.
fn workspace(tag: &str) -> Dir {
    let dir = std::env::temp_dir().join(format!("linterna stage {tag} {}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let dir = Dir(dir.canonicalize().unwrap());
    let root = dir.0.as_path();
    put(
        root,
        "Cargo.toml",
        "[workspace]\nmembers = [\"crates/*\"]\nresolver = \"3\"\n",
    );
    let head = |name: &str, deps: &str| {
        format!(
            "[package]\nname = {name:?}\nversion = \"1.0.0\"\nedition = \"2024\"\n[dependencies]\n{deps}"
        )
    };
    put(root, "crates/linterna/Cargo.toml", head("linterna", ""));
    put(
        root,
        "crates/linterna/src/lib.rs",
        "pub mod d3 {\n    pub struct ModelPack { pub blobs: &'static [&'static [u8]] }\n    pub struct Mesh3dId { pub pack: &'static ModelPack, pub index: u32 }\n}\n",
    );
    let linterna = "linterna = { path = \"../linterna\" }\n";
    let shared = format!("{linterna}shared-props = {{ path = \"../shared-props\" }}\n");
    for (name, deps, model) in [
        ("shared-props", linterna, "shelf"),
        ("foo", &shared, "prop"),
    ] {
        let at = |file: &str| format!("crates/{name}/{file}");
        put(root, &at("Cargo.toml"), head(name, deps));
        put(root, &at("src/lib.rs"), "pub mod models;\n");
        let packed = PackedModel {
            name: model.to_owned(),
            l3d: Vec::new(),
            warnings: Vec::new(),
        };
        let table = models_table(&[packed], "linterna::game").unwrap();
        put(root, &at("src/models.rs"), table);
        put(root, &at(&format!("packed/models/{model}.l3d")), [0u8; 16]);
        put(root, &at(&format!("art/{model}.glb")), triangle_glb());
        let manifest = format!(r#"{{ "models": {{ "{model}": "art/{model}.glb" }} }}"#);
        put(root, &at("assets.json"), manifest);
    }
    put(
        root,
        "crates/foo/src/main.rs",
        "fn main() {\n    print!(\"{} {}\", foo::models::MODELS.blobs[0][8], shared_props::models::MODELS.blobs[0][8]);\n    println!(\" own={} other={}\", cfg!(own_flag), cfg!(other_flag));\n}\n",
    );
    dir
}

fn host() -> String {
    let out = Command::new("rustc").arg("-vV").output().unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    let line = text.lines().find_map(|l| l.strip_prefix("host: "));
    line.unwrap().to_owned()
}

/// Stages and builds the game with `vars` as the releasing shell's environment, and returns what it prints.
fn release(root: &Path, vars: &[(&str, &str)]) -> String {
    let vars: BTreeMap<&str, &str> = vars.iter().copied().collect();
    let env = |k: &str| vars.get(k).map(|v| (*v).to_owned());
    let host = host();
    let stage = ModelStage {
        root,
        package: "foo",
        dir: &root.join("crates/foo"),
        profile: L3d2Profile::DesktopBc,
        targets: &[&host],
        env: &env,
    }
    .write()
    .unwrap()
    .expect("the game has models");
    let mut cmd = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    cmd.current_dir(root)
        .args(["run", "-q", "--offline", "-p", "foo", "--target", &host])
        .env("CARGO_TARGET_DIR", root.join("target"));
    for name in [
        "RUSTFLAGS",
        "CARGO_ENCODED_RUSTFLAGS",
        "CARGO_BUILD_RUSTFLAGS",
    ] {
        cmd.env_remove(name);
    }
    cmd.envs(&vars);
    stage_command(&mut cmd, &stage, &env);
    let out = cmd.output().unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{err}");
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

#[test]
fn a_release_stages_the_models_of_the_crates_it_uses() {
    let dir = workspace("deps");
    // Byte 8 of a pack is its profile: 1 is desktop.
    assert_eq!(release(&dir.0, &[]), "1 1 own=false other=false");
}

#[test]
fn a_used_crate_without_its_sources_keeps_its_packed_models() {
    let dir = workspace("packed");
    std::fs::remove_dir_all(dir.0.join("crates/shared-props/art")).unwrap();
    assert_eq!(release(&dir.0, &[]), "1 0 own=false other=false");
    std::fs::remove_file(dir.0.join("crates/shared-props/assets.json")).unwrap();
    assert_eq!(release(&dir.0, &[]), "1 0 own=false other=false");
}

#[test]
fn a_release_keeps_the_compiler_flags_from_the_environment() {
    let dir = workspace("env");
    let own = "--cfg own_flag";
    assert_eq!(
        release(&dir.0, &[("RUSTFLAGS", own)]),
        "1 1 own=true other=false"
    );
    assert_eq!(
        release(
            &dir.0,
            &[("CARGO_ENCODED_RUSTFLAGS", "--cfg\u{1f}own_flag")]
        ),
        "1 1 own=true other=false"
    );
    assert_eq!(
        release(&dir.0, &[("CARGO_BUILD_RUSTFLAGS", own)]),
        "1 1 own=true other=false"
    );
}

#[test]
fn a_release_keeps_the_compiler_flags_from_the_cargo_config() {
    let dir = workspace("config");
    let build = "[build]\nrustflags = [\"--cfg\", \"own_flag\"]\n";
    put(&dir.0, ".cargo/config.toml", build);
    assert_eq!(release(&dir.0, &[]), "1 1 own=true other=false");
    // Cargo itself ignores the general flags when some are set for the target, so a release does too.
    for (table, own) in [
        (format!("target.{}", host()), false),
        ("target.'cfg(not(target_os = \"none\"))'".to_owned(), false),
        (
            "target.'cfg(all(unix, target_os = \"none\"))'".to_owned(),
            true,
        ),
        (
            "target.'cfg(any(windows, target_family = \"unix\"))'".to_owned(),
            false,
        ),
    ] {
        let text = format!("{build}[{table}]\nrustflags = \"--cfg other_flag\"\n");
        put(&dir.0, ".cargo/config.toml", text);
        assert_eq!(
            release(&dir.0, &[]),
            format!("1 1 own={own} other={}", !own),
            "{table}"
        );
    }
}
