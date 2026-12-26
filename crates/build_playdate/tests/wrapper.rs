//! Tests for Playdate wrapper crate generation, `pdxinfo`, C shim, dependency resolution, and
//! metadata validation.

use build_playdate::wrapper::{
    PlaydateConfig, PlaydateTarget, config_path, engine_dependency, project_dir, write,
};
use builders::{GameInfo, Release, conformance};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

fn sample_game(label: &str, settings: &str) -> GameInfo {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir: PathBuf = std::env::temp_dir().join(format!(
        "build-pd-wrapper-{}-{}-{n}",
        std::process::id(),
        label
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let game = conformance::sample_game(&dir).unwrap();
    std::fs::write(game.dir.join("coin_rush.json"), "{\"lives\":3}").unwrap();
    let manifest = game.dir.join("Cargo.toml");
    let mut text = std::fs::read_to_string(&manifest).unwrap();
    text += "\n[features]\nwindow = []\naudio = []\n\n[package.metadata.linterna]\n";
    text += settings;
    text += "\n[dependencies]\nlinterna = { path = \"../linterna\" }\n";
    std::fs::write(&manifest, text).unwrap();
    GameInfo::load(&dir, "coin_rush").unwrap()
}

fn release(version: &str, build: u32) -> Release {
    Release {
        version: version.into(),
        build,
        signed: false,
    }
}

fn snapshot(root: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut files = BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            if entry.file_type().unwrap().is_dir() {
                stack.push(path);
            } else {
                let rel = path
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                files.insert(rel, std::fs::read(&path).unwrap());
            }
        }
    }
    files
}

#[test]
fn write_generates_wrapper_shim_and_pdxinfo_idempotently() {
    let game = sample_game("defaults", "");
    let rel = release("1.2.3", 42);
    let dir = project_dir(&game);
    assert_eq!(dir, game.root.join("playdate/CoinRush"));
    assert_eq!(config_path(&game), game.dir.join("coin_rush.json"));

    write(&game, &rel, &dir).unwrap();
    let first = snapshot(&dir);
    write(&game, &rel, &dir).unwrap();
    assert_eq!(first, snapshot(&dir), "second write must be idempotent");

    let manifest = std::fs::read_to_string(dir.join("rust/Cargo.toml")).unwrap();
    for expected in [
        "name = \"coin_rush_playdate\"",
        "crate-type = [\"staticlib\"]",
        "coin_rush = { path = \"../../../crates/coin_rush\", default-features = false }",
        "playdate = { path = \"../../../crates/playdate\", default-features = false }",
        "[workspace]",
    ] {
        assert!(
            manifest.lines().any(|line| line == expected),
            "missing `{expected}` in:\n{manifest}"
        );
    }

    let gitignore = std::fs::read_to_string(dir.join("rust/.gitignore")).unwrap();
    assert_eq!(gitignore, "/target\n/Cargo.lock\n");

    let lib = std::fs::read_to_string(dir.join("rust/src/lib.rs")).unwrap();
    for expected in [
        "include_str!(\"../../../../crates/coin_rush/coin_rush.json\")",
        "PlaydatePlayer<coin_rush::CoinRush>",
        "PlaydatePlayer::<coin_rush::CoinRush>::from_json_str(CONFIG, cfg)",
        "dither: Dither::Bayer4x4",
        "crank: CrankMode::Vertical",
        "fps: 50",
        "contrast: 0",
        "invert: false",
        "if lcd_out.is_null()",
        "catch_unwind",
        "linterna_pd_init",
        "linterna_pd_fps",
        "linterna_pd_wants_motion",
        "linterna_pd_update",
        "linterna_pd_shutdown",
    ] {
        assert!(lib.contains(expected), "missing `{expected}` in:\n{lib}");
    }

    let pdxinfo = std::fs::read_to_string(dir.join("source/pdxinfo")).unwrap();
    assert_eq!(
        pdxinfo,
        "name=Coin Rush\nauthor=Linterna\ndescription=Coin Rush\nbundleID=dev.seriousbusiness.coin_rush\nversion=1.2.3\nbuildNumber=42\n"
    );

    let shim = std::fs::read_to_string(dir.join("c/pd_shim.c")).unwrap();
    for expected in [
        "#include \"pd_api.h\"",
        "#include <stdint.h>",
        "#include <string.h>",
        "#ifdef _WINDLL",
        "__declspec(dllexport)",
        "eventHandler(PlaydateAPI* pd, PDSystemEvent event, uint32_t arg)",
        "linterna_pd_init(void)",
        "linterna_pd_fps(void)",
        "linterna_pd_wants_motion(void)",
        "linterna_pd_update(",
        "linterna_pd_shutdown(void)",
        "kEventInit",
        "kEventTerminate",
        "kAccelerometer",
        "setPeripheralsEnabled(kAccelerometer)",
        "setRefreshRate((float)linterna_pd_fps())",
        "setUpdateCallback(linterna_update_cb, pd)",
        "getButtonState(&current, NULL, NULL)",
        "getCrankAngle()",
        "getCrankChange()",
        "isCrankDocked()",
        "getAccelerometer(&ax, &ay, &az)",
        "markUpdatedRows(0, 239)",
    ] {
        assert!(shim.contains(expected), "missing `{expected}` in:\n{shim}");
    }

    let _ = std::fs::remove_dir_all(&game.root);
}

#[test]
fn custom_metadata_overrides_wrapper_and_pdxinfo() {
    let settings = "\
playdate_game = \"game::Rush\"
playdate_features = [\"audio\"]
playdate_dither = \"threshold\"
playdate_threshold = 96
playdate_crank = \"aim\"
playdate_fps = 30
playdate_contrast = -25
playdate_invert = true
playdate_author = \"Serious Business\"
playdate_description = \"Arcade coin dash\"
playdate_bundle_id = \"com.example.coin-rush\"
playdate_target = \"device\"
";
    let game = sample_game("custom", settings);
    let cfg = PlaydateConfig::from_game(&game).unwrap();
    assert_eq!(cfg.target, PlaydateTarget::Device);
    assert_eq!(cfg.target.as_str(), "device");

    let dir = project_dir(&game);
    write(&game, &release("2.0.0", 7), &dir).unwrap();

    let manifest = std::fs::read_to_string(dir.join("rust/Cargo.toml")).unwrap();
    assert!(
        manifest.contains(
            "coin_rush = { path = \"../../../crates/coin_rush\", default-features = false, features = [\"audio\"] }"
        ),
        "{manifest}"
    );
    let lib = std::fs::read_to_string(dir.join("rust/src/lib.rs")).unwrap();
    for expected in [
        "PlaydatePlayer<coin_rush::game::Rush>",
        "dither: Dither::Threshold(96)",
        "crank: CrankMode::Aim",
        "fps: 30",
        "contrast: -25",
        "invert: true",
    ] {
        assert!(lib.contains(expected), "missing `{expected}` in:\n{lib}");
    }
    let pdxinfo = std::fs::read_to_string(dir.join("source/pdxinfo")).unwrap();
    assert_eq!(
        pdxinfo,
        "name=Coin Rush\nauthor=Serious Business\ndescription=Arcade coin dash\nbundleID=com.example.coin-rush\nversion=2.0.0\nbuildNumber=7\n"
    );

    let _ = std::fs::remove_dir_all(&game.root);
}

#[test]
fn engine_dependency_resolves_git_and_path_sources() {
    let path_dep =
        engine_dependency("playdate", None, Path::new("../../../crates/playdate")).unwrap();
    assert_eq!(
        path_dep,
        "playdate = { path = \"../../../crates/playdate\", default-features = false }"
    );

    let url = "git+ssh://git@example.com/studio/linterna.git";
    assert_eq!(
        engine_dependency(
            "playdate",
            Some(&format!("{url}?rev=0d2e218#0d2e218c66c6")),
            Path::new("/unused"),
        )
        .unwrap(),
        "playdate = { git = \"ssh://git@example.com/studio/linterna.git\", rev = \"0d2e218\", default-features = false }"
    );
    assert_eq!(
        engine_dependency(
            "playdate",
            Some(&format!("{url}?branch=develop#0d2e218c66c6")),
            Path::new("/unused"),
        )
        .unwrap(),
        "playdate = { git = \"ssh://git@example.com/studio/linterna.git\", branch = \"develop\", default-features = false }"
    );
    assert_eq!(
        engine_dependency(
            "playdate",
            Some(&format!("{url}#0d2e218c66c6")),
            Path::new("/unused"),
        )
        .unwrap(),
        "playdate = { git = \"ssh://git@example.com/studio/linterna.git\", default-features = false }"
    );
    assert!(
        engine_dependency(
            "playdate",
            Some("registry+https://github.com/rust-lang/crates.io-index"),
            Path::new("/unused"),
        )
        .is_err()
    );
}

#[test]
fn invalid_metadata_settings_are_rejected() {
    let cases = [
        (
            "bad-game",
            "playdate_game = \"Rush>(); evil\"\n",
            "playdate_game",
        ),
        (
            "bad-features",
            "playdate_features = \"audio\"\n",
            "playdate_features",
        ),
        (
            "bad-feature-char",
            "playdate_features = [\"a b\"]\n",
            "playdate_features",
        ),
        (
            "bad-dither",
            "playdate_dither = \"floyd\"\n",
            "playdate_dither",
        ),
        (
            "bad-threshold-hi",
            "playdate_threshold = 256\n",
            "playdate_threshold",
        ),
        (
            "bad-threshold-neg",
            "playdate_threshold = -1\n",
            "playdate_threshold",
        ),
        ("bad-crank", "playdate_crank = \"spin\"\n", "playdate_crank"),
        ("bad-fps-zero", "playdate_fps = 0\n", "playdate_fps"),
        ("bad-fps-hi", "playdate_fps = 60\n", "playdate_fps"),
        (
            "bad-contrast-lo",
            "playdate_contrast = -101\n",
            "playdate_contrast",
        ),
        (
            "bad-contrast-hi",
            "playdate_contrast = 101\n",
            "playdate_contrast",
        ),
        (
            "bad-invert",
            "playdate_invert = \"yes\"\n",
            "playdate_invert",
        ),
        (
            "bad-author-empty",
            "playdate_author = \"   \"\n",
            "playdate_author",
        ),
        (
            "bad-author-nl",
            "playdate_author = \"a\\nb\"\n",
            "playdate_author",
        ),
        (
            "bad-desc-nl",
            "playdate_description = \"a\\nb\"\n",
            "playdate_description",
        ),
        (
            "bad-bundle-one",
            "playdate_bundle_id = \"single\"\n",
            "playdate_bundle_id",
        ),
        (
            "bad-bundle-digit",
            "playdate_bundle_id = \"com.1bad.game\"\n",
            "playdate_bundle_id",
        ),
        (
            "bad-bundle-space",
            "playdate_bundle_id = \"com.bad id.game\"\n",
            "playdate_bundle_id",
        ),
        (
            "bad-target",
            "playdate_target = \"emulator\"\n",
            "playdate_target",
        ),
    ];
    for (label, settings, key) in cases {
        let game = sample_game(label, settings);
        let err = PlaydateConfig::from_game(&game).unwrap_err().to_string();
        assert!(
            err.contains(key),
            "{label}: expected error mentioning `{key}`, got: {err}"
        );
        let _ = std::fs::remove_dir_all(&game.root);
    }
}
