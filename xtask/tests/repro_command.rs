//! BR-6: `cargo xtask repro <bundle> --package <pkg>` finds the package's folder and binary with `cargo metadata`
//! and runs that binary with `LINTERNA_REPRO` set to the request, which writes the test into the package's `tests/`.

use serde_json::json;
use std::path::Path;
use xtask::repro::{ENV, Request, bundle_game, command, request, target};

fn metadata() -> serde_json::Value {
    let bin = |name: &str| json!({"name": name, "kind": ["bin"]});
    json!({"packages": [
        {"name": "pong", "manifest_path": "/repo/crates/pong/Cargo.toml",
         "targets": [{"name": "pong", "kind": ["lib"]}, bin("pong")]},
        {"name": "samples", "manifest_path": "/repo/crates/samples/Cargo.toml",
         "targets": [{"name": "samples", "kind": ["lib"]}, bin("dodge"), bin("platformer")]},
        {"name": "lib_only", "manifest_path": "/repo/crates/lib_only/Cargo.toml",
         "targets": [{"name": "lib_only", "kind": ["lib"]}]}
    ]})
}

#[test]
fn the_binary_is_the_one_named_or_the_game_or_the_package() {
    let m = metadata();
    let t = target(&m, "samples", None, "dodge").unwrap();
    assert_eq!(t.dir, Path::new("/repo/crates/samples"));
    assert_eq!(t.bin, "dodge");
    assert_eq!(target(&m, "pong", None, "pong").unwrap().bin, "pong");
    assert_eq!(target(&m, "pong", None, "other").unwrap().bin, "pong");
    assert_eq!(
        target(&m, "samples", Some("platformer"), "dodge")
            .unwrap()
            .bin,
        "platformer"
    );
    let err = target(&m, "samples", None, "tag").unwrap_err().to_string();
    assert!(
        err.contains("--bin") && err.contains("dodge, platformer"),
        "{err}"
    );
    let err = target(&m, "samples", Some("tag"), "dodge")
        .unwrap_err()
        .to_string();
    assert!(err.contains("no binary \"tag\""), "{err}");
    let err = target(&m, "lib_only", None, "x").unwrap_err().to_string();
    assert!(err.contains("has no binary"), "{err}");
    let err = target(&m, "nope", None, "x").unwrap_err().to_string();
    assert!(
        err.contains("no package \"nope\"") && err.contains("pong, samples, lib_only"),
        "{err}"
    );
}

#[test]
fn the_game_is_read_from_a_bundle_file_or_a_report_folder() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("repro_command_bundle");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("dodge-t5")).unwrap();
    let bundle = json!({"version": 1, "game": "dodge", "tick": 5}).to_string();
    std::fs::write(dir.join("dodge-t5/bundle.json"), &bundle).unwrap();
    std::fs::write(dir.join("b.json"), &bundle).unwrap();
    assert_eq!(bundle_game(&dir.join("dodge-t5")).unwrap(), "dodge");
    assert_eq!(bundle_game(&dir.join("b.json")).unwrap(), "dodge");
    std::fs::write(dir.join("bad.json"), "{}").unwrap();
    let err = bundle_game(&dir.join("bad.json")).unwrap_err().to_string();
    assert!(err.contains("game"), "{err}");
    assert!(bundle_game(&dir.join("missing.json")).is_err());
}

#[test]
fn the_request_is_the_facade_s_repro_request() {
    let root = Path::new("/repo");
    let r = request(
        root,
        Path::new("bug-reports/dodge-t5"),
        Path::new("/repo/crates/samples"),
        Some("/alive == true"),
    );
    assert_eq!(
        r,
        Request {
            bundle: "/repo/bug-reports/dodge-t5".into(),
            tests: "/repo/crates/samples/tests".into(),
            expect: Some("/alive == true".into()),
        }
    );
    assert_eq!(
        serde_json::to_value(&r).unwrap(),
        json!({"bundle": "/repo/bug-reports/dodge-t5", "tests": "/repo/crates/samples/tests",
               "expect": "/alive == true"})
    );
    let plain = request(
        root,
        Path::new("/abs/b.json"),
        Path::new("/repo/crates/pong"),
        None,
    );
    assert_eq!(plain.bundle, Path::new("/abs/b.json"));
    assert_eq!(serde_json::to_value(&plain).unwrap()["expect"], json!(null));
}

#[test]
fn the_command_runs_the_game_binary_with_the_request() {
    let r = request(
        Path::new("/repo"),
        Path::new("b.json"),
        Path::new("/repo/crates/samples"),
        None,
    );
    let cmd = command(Path::new("/repo"), "samples", "dodge", &r).unwrap();
    let args: Vec<_> = cmd
        .get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    assert_eq!(args, ["run", "--locked", "-p", "samples", "--bin", "dodge"]);
    assert_eq!(cmd.get_current_dir(), Some(Path::new("/repo")));
    let envs: Vec<_> = cmd
        .get_envs()
        .map(|(k, v)| {
            (
                k.to_string_lossy().into_owned(),
                v.map(|v| v.to_string_lossy().into_owned()),
            )
        })
        .collect();
    assert!(envs.contains(&(ENV.to_string(), Some(serde_json::to_string(&r).unwrap()))));
    assert!(envs.contains(&("LINTERNA_NO_DEVICES".to_string(), Some("1".to_string()))));
    assert_eq!(ENV, "LINTERNA_REPRO");
}
