//! Playdate builder tests: conformance, `needs` checks (SDK, `pdc`, `cc`, config JSON,
//! `device` target), and full mock `cargo` + `cc` + `pdc` simulator `.pdx` builds.

use build_playdate::tools::discover_pdc;
use build_playdate::{Playdate, Tools};
use builders::{Builder, GameInfo, Signing, conformance};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

fn sample_game(label: &str, settings: &str) -> GameInfo {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "build-pd-builder-{}-{}-{n}",
        std::process::id(),
        label
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let game = conformance::sample_game(&dir).unwrap();
    std::fs::write(game.dir.join("coin_rush.json"), "{}").unwrap();
    let manifest = game.dir.join("Cargo.toml");
    let mut text = std::fs::read_to_string(&manifest).unwrap();
    text += "\n[package.metadata.linterna]\n";
    text += settings;
    text += "\n[dependencies]\nlinterna = { path = \"../linterna\" }\n";
    std::fs::write(&manifest, text).unwrap();
    GameInfo::load(&dir, "coin_rush").unwrap()
}

fn make_executable(path: &Path, content: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
    let status = Command::new("chmod").arg("+x").arg(path).status().unwrap();
    assert!(status.success(), "chmod +x failed on {}", path.display());
}

fn fake_sdk(root: &Path) -> PathBuf {
    let sdk = root.join("target/fake-sdk");
    std::fs::create_dir_all(sdk.join("C_API")).unwrap();
    std::fs::write(sdk.join("C_API/pd_api.h"), "/* stub */\n").unwrap();
    sdk
}

const MOCK_CARGO: &str = r#"#!/bin/sh
set -eu
here=$(dirname "$0")
printf '%s\n' "$*" >> "$here/cargo_args.txt"
sub="$1"
if [ "$sub" = "metadata" ]; then
    touch "$PWD/Cargo.lock"
    printf '{"packages":[]}\n'
    exit 0
fi
ext="${MOCK_STATICLIB_EXT:-a}"
if [ "$ext" = "lib" ]; then
    lib="$PWD/target/release/coin_rush_playdate.lib"
else
    lib="$PWD/target/release/libcoin_rush_playdate.a"
fi
mkdir -p "$(dirname "$lib")"
printf 'FAKE-STATICLIB' > "$lib"
printf '{"reason":"compiler-artifact","target":{"name":"coin_rush_playdate","kind":["staticlib"]},"filenames":["%s"]}\n' "$lib"
"#;

const MOCK_CC: &str = r#"#!/bin/sh
set -eu
here=$(dirname "$0")
printf '%s\n' "$*" > "$here/cc_args.txt"
out=""
prev=""
for arg in "$@"; do
    if [ "$prev" = "-o" ]; then
        out="$arg"
    fi
    case "$arg" in
        -Fe:*) out="${arg#-Fe:}" ;;
    esac
    prev="$arg"
done
mkdir -p "$(dirname "$out")"
printf 'FAKE-PDEX-BINARY' > "$out"
"#;

const MOCK_PDC: &str = r#"#!/bin/sh
set -eu
here=$(dirname "$0")
printf '%s\n' "$*" > "$here/pdc_args.txt"
src="$1"
dst="$2"
mkdir -p "$dst"
cp -R "$src"/. "$dst"/
"#;

#[test]
fn the_playdate_builder_conforms() {
    let game = sample_game("conforms", "");
    let sdk = fake_sdk(&game.root);
    let pdc = sdk.join("bin/pdc");
    let cc = game.root.join("target/fake-bin/cc");
    std::fs::create_dir_all(pdc.parent().unwrap()).unwrap();
    std::fs::create_dir_all(cc.parent().unwrap()).unwrap();
    std::fs::write(&pdc, "").unwrap();
    std::fs::write(&cc, "").unwrap();
    let builder = Playdate::with_tools(Tools {
        host_os: "macos",
        sdk_dir: Some(sdk),
        pdc: Some(pdc),
        cc,
        cargo: "cargo".into(),
    });
    assert_eq!(builder.platform(), "playdate");
    conformance::check(&builder, &game).unwrap();
    let _ = std::fs::remove_dir_all(&game.root);
}

#[test]
fn needs_reports_missing_config_sdk_pdc_and_cc() {
    let game = sample_game("missing-needs", "");
    std::fs::remove_file(game.dir.join("coin_rush.json")).unwrap();
    let release = game.release(false).unwrap();

    let missing_mac = Playdate::with_tools(Tools {
        host_os: "macos",
        sdk_dir: None,
        pdc: None,
        cc: game.root.join("target/missing/cc"),
        cargo: "cargo".into(),
    });
    let needs = missing_mac.needs(&game, &release);
    assert_eq!(needs.len(), 4, "expected config, sdk, pdc, cc: {needs:?}");
    assert!(needs.iter().any(|n| n.what.contains("coin_rush.json")));
    assert!(needs.iter().any(|n| {
        n.what.contains("pd_api.h")
            && n.fix.contains("brew install --cask playdate-simulator")
            && n.fix.contains("https://play.date/dev/")
    }));
    assert!(needs.iter().any(|n| n.what.contains("pdc")));
    assert!(
        needs
            .iter()
            .any(|n| { n.what.contains("C compiler") && n.fix.contains("xcode-select --install") })
    );

    // Linux host should not suggest Homebrew.
    let missing_linux = Playdate::with_tools(Tools {
        host_os: "linux",
        sdk_dir: None,
        pdc: None,
        cc: game.root.join("target/missing/cc"),
        cargo: "cargo".into(),
    });
    let linux_needs = missing_linux.needs(&game, &release);
    assert!(linux_needs.iter().any(|n| {
        n.what.contains("pd_api.h")
            && n.fix.contains("https://play.date/dev/")
            && !n.fix.contains("brew")
    }));

    // When all prerequisites exist, needs is empty.
    std::fs::write(game.dir.join("coin_rush.json"), "{}").unwrap();
    let sdk = fake_sdk(&game.root);
    let pdc = sdk.join("bin/pdc");
    let cc = game.root.join("target/fake-bin/cc");
    std::fs::create_dir_all(pdc.parent().unwrap()).unwrap();
    std::fs::create_dir_all(cc.parent().unwrap()).unwrap();
    std::fs::write(&pdc, "").unwrap();
    std::fs::write(&cc, "").unwrap();
    assert_eq!(discover_pdc(Some(&sdk)).as_deref(), Some(pdc.as_path()));
    let ready = Playdate::with_tools(Tools {
        host_os: "macos",
        sdk_dir: Some(sdk),
        pdc: Some(pdc),
        cc,
        cargo: "cargo".into(),
    });
    assert!(ready.needs(&game, &release).is_empty());

    let _ = std::fs::remove_dir_all(&game.root);
}

#[test]
fn device_target_reports_no_std_requirements_in_needs_and_build() {
    let game = sample_game("device-target", "playdate_target = \"device\"\n");
    let release = game.release(false).unwrap();
    let sdk = fake_sdk(&game.root);
    let pdc = sdk.join("bin/pdc");
    let cc = game.root.join("target/fake-bin/cc");
    std::fs::create_dir_all(pdc.parent().unwrap()).unwrap();
    std::fs::create_dir_all(cc.parent().unwrap()).unwrap();
    std::fs::write(&pdc, "").unwrap();
    std::fs::write(&cc, "").unwrap();
    let builder = Playdate::with_tools(Tools {
        host_os: "macos",
        sdk_dir: Some(sdk),
        pdc: Some(pdc),
        cc,
        cargo: "cargo".into(),
    });

    let needs = builder.needs(&game, &release);
    assert_eq!(needs.len(), 1, "{needs:?}");
    let combined = format!("{} {}", needs[0].what, needs[0].fix);
    for expected in ["arm-none-eabi-gcc", "thumbv7em-none-eabihf", "no_std"] {
        assert!(
            combined.contains(expected),
            "missing `{expected}` in {combined}"
        );
    }

    builder.prepare(&game, &release).unwrap();
    let out = game.root.join("out");
    std::fs::create_dir_all(&out).unwrap();
    let err = builder
        .build(&game, &release, &out)
        .unwrap_err()
        .to_string();
    for expected in ["arm-none-eabi-gcc", "thumbv7em-none-eabihf", "no_std"] {
        assert!(err.contains(expected), "missing `{expected}` in {err}");
    }

    let _ = std::fs::remove_dir_all(&game.root);
}

#[test]
fn invalid_metadata_is_reported_in_needs_and_prepare() {
    let game = sample_game("bad-meta", "playdate_fps = 99\n");
    let release = game.release(false).unwrap();
    let builder = Playdate::with_tools(Tools {
        host_os: "macos",
        sdk_dir: None,
        pdc: None,
        cc: "cc".into(),
        cargo: "cargo".into(),
    });
    let needs = builder.needs(&game, &release);
    assert!(
        needs.iter().any(|n| n.what.contains("playdate_fps")),
        "{needs:?}"
    );
    let err = builder.prepare(&game, &release).unwrap_err().to_string();
    assert!(err.contains("playdate_fps"), "{err}");
    let _ = std::fs::remove_dir_all(&game.root);
}

#[test]
fn mock_simulator_build_packages_pdx_for_macos_linux_and_windows() {
    if !cfg!(unix) {
        return;
    }
    let cases = [
        (
            "macos",
            "-dynamiclib",
            "pdex.dylib",
            "a",
            "libcoin_rush_playdate.a",
        ),
        (
            "linux",
            "-shared -fPIC",
            "pdex.so",
            "a",
            "libcoin_rush_playdate.a",
        ),
        (
            "windows",
            "-LD -D_WINDLL",
            "pdex.dll",
            "lib",
            "coin_rush_playdate.lib",
        ),
    ];
    for (host_os, expected_flag, pdex_name, ext, lib_name) in cases {
        let game = sample_game(&format!("build-{host_os}"), "");
        let release = game.release(false).unwrap();
        let sdk = fake_sdk(&game.root);
        let tools_dir = game.root.join("target/mock-tools");
        let mock_cargo = tools_dir.join("cargo");
        let mock_cc = tools_dir.join("cc");
        let mock_pdc = tools_dir.join("pdc");
        make_executable(
            &mock_cargo,
            &MOCK_CARGO.replace("${MOCK_STATICLIB_EXT:-a}", ext),
        );
        make_executable(&mock_cc, MOCK_CC);
        make_executable(&mock_pdc, MOCK_PDC);

        let builder = Playdate::with_tools(Tools {
            host_os,
            sdk_dir: Some(sdk.clone()),
            pdc: Some(mock_pdc),
            cc: mock_cc,
            cargo: mock_cargo,
        });

        builder.prepare(&game, &release).unwrap();
        std::fs::write(
            game.root.join("playdate/CoinRush/source/card.txt"),
            "launcher-card",
        )
        .unwrap();

        let out = game.root.join("out");
        std::fs::create_dir_all(&out).unwrap();
        let artifacts = builder.build(&game, &release, &out).unwrap();
        assert_eq!(artifacts.len(), 1);
        assert_eq!(artifacts[0].path, PathBuf::from("CoinRush-1.0.0-1.pdx"));
        assert_eq!(artifacts[0].kind, "pdx");
        assert_eq!(artifacts[0].signing, Signing::NotNeeded);

        // Staging temp folder inside `out` must be cleaned up.
        let out_entries: Vec<_> = std::fs::read_dir(&out)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(out_entries, vec!["CoinRush-1.0.0-1.pdx"]);

        let cargo_args = std::fs::read_to_string(tools_dir.join("cargo_args.txt")).unwrap();
        assert!(
            cargo_args.contains("metadata --format-version 1"),
            "{cargo_args}"
        );
        assert!(
            cargo_args.contains("build --locked --release"),
            "{cargo_args}"
        );

        let cc_args = std::fs::read_to_string(tools_dir.join("cc_args.txt")).unwrap();
        assert!(cc_args.contains("-DTARGET_SIMULATOR=1"), "{cc_args}");
        assert!(cc_args.contains("-DTARGET_EXTENSION=1"), "{cc_args}");
        let expected_inc = format!("-I{}", sdk.join("C_API").display());
        assert!(
            cc_args.contains(&expected_inc),
            "missing {expected_inc} in {cc_args}"
        );
        for tok in expected_flag.split_whitespace() {
            assert!(
                cc_args.contains(tok),
                "{host_os}: missing `{tok}` in {cc_args}"
            );
        }
        assert!(cc_args.contains("pd_shim.c"), "{cc_args}");
        assert!(cc_args.contains(lib_name), "{cc_args}");

        let pdc_args = std::fs::read_to_string(tools_dir.join("pdc_args.txt")).unwrap();
        assert!(pdc_args.contains("CoinRush-1.0.0-1.pdx"), "{pdc_args}");

        let pdx_dir = out.join(&artifacts[0].path);
        assert!(pdx_dir.join(pdex_name).is_file(), "missing {pdex_name}");
        assert!(pdx_dir.join("pdxinfo").is_file(), "missing pdxinfo");
        assert_eq!(
            std::fs::read_to_string(pdx_dir.join("card.txt")).unwrap(),
            "launcher-card"
        );
        let pdxinfo = std::fs::read_to_string(pdx_dir.join("pdxinfo")).unwrap();
        assert!(
            pdxinfo.contains("version=1.0.0\nbuildNumber=1\n"),
            "{pdxinfo}"
        );

        let version: serde_json::Value =
            serde_json::from_slice(&std::fs::read(pdx_dir.join("version.json")).unwrap()).unwrap();
        assert_eq!(
            version,
            serde_json::json!({
                "version": "1.0.0",
                "build": 1,
                "target": "simulator",
            })
        );

        let _ = std::fs::remove_dir_all(&game.root);
    }
}
