//! Generalized `cargo xtask bundle` support across all macOS and browser games.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use xtask::bundle::{
    Game, Target, build_named, bundle_paths, bundle_paths_for, stage_web_bundle, valid_games,
    write_mac_bundle,
};

static COUNTER: AtomicU32 = AtomicU32::new(0);

struct ScratchDir(PathBuf);

impl ScratchDir {
    fn new(tag: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!(
            "xtask-bundle-games-{tag}-{}-{nanos}-{n}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Reads the string literals returned by `pub fn games()` in `crates/app/src/registry.rs`.
fn app_bundled_games() -> Vec<String> {
    let source = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../crates/app/src/registry.rs"
    ))
    .unwrap();
    let body = source
        .split("pub fn games()")
        .nth(1)
        .expect("registry.rs defines pub fn games()");
    let slice = body
        .split("&[")
        .nth(1)
        .and_then(|rest| rest.split(']').next())
        .expect("pub fn games() returns a string slice literal");
    slice
        .split(',')
        .map(|item| item.trim().trim_matches('"').to_string())
        .filter(|item| !item.is_empty())
        .collect()
}

#[test]
fn valid_games_match_app_bundled_games_for_mac_and_web_games_for_web() {
    let mac = valid_games(Target::Mac);
    assert_eq!(mac, ["pong", "lantern", "particles"]);
    let app_games = app_bundled_games();
    let app_refs: Vec<&str> = app_games.iter().map(String::as_str).collect();
    assert_eq!(mac, app_refs);

    let web = valid_games(Target::Web);
    let expected_web: Vec<&str> = xtask::web::GAMES.iter().map(|g| g.name).collect();
    assert_eq!(web, expected_web);
    assert_eq!(
        web,
        [
            "pong",
            "lantern",
            "playground",
            "teatime",
            "garden",
            "video_demo"
        ]
    );
}

#[test]
fn mac_bundle_paths_include_particles() {
    let contents = PathBuf::from("dist/mac/Particles.app/Contents");
    assert_eq!(
        bundle_paths_for("particles", Target::Mac).unwrap(),
        [
            contents.join("MacOS").join("particles"),
            contents.join("Info.plist"),
            contents.join("Resources"),
        ]
    );
}

#[test]
fn web_bundle_paths_include_playground_and_all_teatime_files() {
    let playground = PathBuf::from("dist/web-bundle/playground");
    assert_eq!(
        bundle_paths_for("playground", Target::Web).unwrap(),
        [
            playground.join("index.html"),
            playground.join("linterna_web.js"),
            playground.join("linterna_web_bg.wasm"),
            playground.join("README.md"),
        ]
    );

    let teatime = PathBuf::from("dist/web-bundle/teatime");
    assert_eq!(
        bundle_paths_for("teatime", Target::Web).unwrap(),
        [
            teatime.join("index.html"),
            teatime.join("embed.html"),
            teatime.join("play.js"),
            teatime.join("linterna_web.js"),
            teatime.join("linterna_web_bg.wasm"),
            teatime.join("README.md"),
        ]
    );
}

#[test]
fn legacy_pong_and_lantern_bundle_paths_match_generalized_api() {
    for (slug, game) in [("pong", Game::Pong), ("lantern", Game::Lantern)] {
        for target in [Target::Mac, Target::Web] {
            assert_eq!(
                bundle_paths_for(slug, target).unwrap(),
                bundle_paths(game, target)
            );
        }
    }
}

#[test]
fn stage_web_bundle_copies_all_teatime_artifacts_and_reports_missing_files() {
    let scratch = ScratchDir::new("web-teatime");
    let source = scratch.path().join("dist/web/teatime");
    std::fs::create_dir_all(&source).unwrap();
    let artifacts: [(&str, &[u8]); 5] = [
        ("index.html", b"<!doctype html><title>Teatime</title>"),
        ("embed.html", b"<!doctype html><canvas></canvas>"),
        ("play.js", b"export const start = () => {};"),
        ("linterna_web.js", b"export default function init() {}"),
        ("linterna_web_bg.wasm", b"\0asm\x01\0\0\0"),
    ];
    for (name, bytes) in artifacts {
        std::fs::write(source.join(name), bytes).unwrap();
    }

    let destination = stage_web_bundle(scratch.path(), "teatime").unwrap();
    assert_eq!(destination, scratch.path().join("dist/web-bundle/teatime"));
    for (name, bytes) in artifacts {
        assert_eq!(std::fs::read(destination.join(name)).unwrap(), bytes);
    }
    let readme = std::fs::read_to_string(destination.join("README.md")).unwrap();
    assert!(
        readme.contains("Keep all files in this directory together."),
        "{readme}"
    );

    let missing_scratch = ScratchDir::new("web-missing");
    let missing_source = missing_scratch.path().join("dist/web/teatime");
    std::fs::create_dir_all(&missing_source).unwrap();
    for (name, bytes) in artifacts {
        if name != "play.js" {
            std::fs::write(missing_source.join(name), bytes).unwrap();
        }
    }
    let err = stage_web_bundle(missing_scratch.path(), "teatime")
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("play.js") && err.contains(&missing_source.display().to_string()),
        "{err}"
    );
}

#[test]
fn write_mac_bundle_assembles_particles_app_bundle() {
    let scratch = ScratchDir::new("mac-particles");
    let binary = scratch.path().join("linterna-release");
    let binary_bytes = b"fake-linterna-mach-o-binary";
    std::fs::write(&binary, binary_bytes).unwrap();

    let app = write_mac_bundle(scratch.path(), "particles", &binary).unwrap();
    assert_eq!(app, scratch.path().join("dist/mac/Particles.app"));

    let contents = app.join("Contents");
    assert_eq!(
        std::fs::read(contents.join("MacOS/particles")).unwrap(),
        binary_bytes
    );
    assert!(contents.join("Resources").is_dir());

    let plist = std::fs::read_to_string(contents.join("Info.plist")).unwrap();
    for (key, value) in [
        ("CFBundleName", "Particles"),
        ("CFBundleIdentifier", "dev.linterna.particles"),
        ("CFBundleExecutable", "particles"),
    ] {
        assert!(
            plist.contains(&format!("<key>{key}</key>\n    <string>{value}</string>")),
            "{plist}"
        );
    }
}

#[test]
fn unknown_and_target_mismatched_games_report_valid_games_for_the_target() {
    for slug in ["missing", "teatime", "playground"] {
        let err = bundle_paths_for(slug, Target::Mac).unwrap_err().to_string();
        assert!(err.contains(slug), "{err}");
        for valid in ["pong", "lantern", "particles"] {
            assert!(err.contains(valid), "{err}");
        }
        let build_err = build_named(Path::new("."), slug, Target::Mac)
            .unwrap_err()
            .to_string();
        assert!(
            build_err.contains(slug) && build_err.contains("particles"),
            "{build_err}"
        );
    }

    for slug in ["missing", "particles"] {
        let err = bundle_paths_for(slug, Target::Web).unwrap_err().to_string();
        assert!(err.contains(slug), "{err}");
        for valid in ["pong", "lantern", "playground", "teatime"] {
            assert!(err.contains(valid), "{err}");
        }
        let build_err = build_named(Path::new("."), slug, Target::Web)
            .unwrap_err()
            .to_string();
        assert!(
            build_err.contains(slug) && build_err.contains("teatime"),
            "{build_err}"
        );
    }
}

#[test]
fn cli_bundle_accepts_target_specific_names_and_reports_valid_games_on_unknown() {
    let help_out = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["bundle", "--help"])
        .output()
        .unwrap();
    assert!(help_out.status.success());
    let help_stdout = String::from_utf8_lossy(&help_out.stdout);
    for game in ["particles", "playground", "teatime"] {
        assert!(help_stdout.contains(game), "{help_stdout}");
    }

    let web_out = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["bundle", "missing", "--target", "web"])
        .output()
        .unwrap();
    assert!(!web_out.status.success());
    let web_stderr = String::from_utf8_lossy(&web_out.stderr);
    assert!(web_stderr.contains("missing"), "{web_stderr}");
    for valid in ["pong", "lantern", "playground", "teatime"] {
        assert!(web_stderr.contains(valid), "{web_stderr}");
    }

    let mac_out = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["bundle", "missing", "--target", "mac"])
        .output()
        .unwrap();
    assert!(!mac_out.status.success());
    let mac_stderr = String::from_utf8_lossy(&mac_out.stderr);
    assert!(mac_stderr.contains("missing"), "{mac_stderr}");
    for valid in ["pong", "lantern", "particles"] {
        assert!(mac_stderr.contains(valid), "{mac_stderr}");
    }

    let mac_mismatch_out = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["bundle", "teatime", "--target", "mac"])
        .output()
        .unwrap();
    assert!(!mac_mismatch_out.status.success());
    let mac_mismatch_stderr = String::from_utf8_lossy(&mac_mismatch_out.stderr);
    assert!(
        mac_mismatch_stderr.contains("unknown macOS game")
            && mac_mismatch_stderr.contains("teatime"),
        "{mac_mismatch_stderr}"
    );
    for valid in ["pong", "lantern", "particles"] {
        assert!(mac_mismatch_stderr.contains(valid), "{mac_mismatch_stderr}");
    }

    let web_mismatch_out = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["bundle", "particles", "--target", "web"])
        .output()
        .unwrap();
    assert!(!web_mismatch_out.status.success());
    let web_mismatch_stderr = String::from_utf8_lossy(&web_mismatch_out.stderr);
    assert!(
        web_mismatch_stderr.contains("unknown web game")
            && web_mismatch_stderr.contains("particles"),
        "{web_mismatch_stderr}"
    );
    for valid in ["pong", "lantern", "playground", "teatime"] {
        assert!(web_mismatch_stderr.contains(valid), "{web_mismatch_stderr}");
    }
}
