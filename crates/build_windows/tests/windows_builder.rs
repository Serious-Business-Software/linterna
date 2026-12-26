//! Windows builder tests: conformance, host/cross needs, metadata validation, Homebrew LLVM PATH
//! prepending, GUI subsystem & static CRT rustflags, pre-existing rustflags preservation, and
//! zip packaging with `version.json`.

use build_windows::tools::{merged_rustflags, rustflags_env_key};
use build_windows::{Tools, Windows};
use builders::{Builder, GameInfo, Signing, conformance};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

fn sample_game(label: &str, settings: &str) -> GameInfo {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "build-win-builder-{}-{}-{n}",
        std::process::id(),
        label
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let game = conformance::sample_game(&dir).unwrap();
    if !settings.is_empty() {
        let manifest = game.dir.join("Cargo.toml");
        let mut text = std::fs::read_to_string(&manifest).unwrap();
        text += "\n[package.metadata.linterna]\n";
        text += settings;
        std::fs::write(&manifest, text).unwrap();
    }
    GameInfo::load(&dir, "coin_rush").unwrap()
}

fn target_present(_: &Path, _: &str) -> bool {
    true
}

fn target_missing(_: &Path, _: &str) -> bool {
    false
}

fn make_executable(path: &Path, content: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
    let status = Command::new("chmod").arg("+x").arg(path).status().unwrap();
    assert!(status.success(), "chmod +x failed on {}", path.display());
}

fn fake_llvm_dir(root: &Path) -> PathBuf {
    let dir = root.join("target/fake-llvm/bin");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("lld-link"), "").unwrap();
    std::fs::write(dir.join("clang-cl"), "").unwrap();
    dir
}

/// Mock `cargo` script that records argv, PATH, and target rustflags, writes a fake `.exe`, and
/// emits a Cargo `compiler-artifact` JSON line on stdout.
const MOCK_CARGO: &str = r#"#!/bin/sh
set -eu
here=$(dirname "$0")
printf '%s\n' "$*" > "$here/args.txt"
printf '%s\n' "$PATH" > "$here/path.txt"
printf '%s\n' "${CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS:-}" > "$here/rustflags_x64.txt"
printf '%s\n' "${CARGO_TARGET_AARCH64_PC_WINDOWS_MSVC_RUSTFLAGS:-}" > "$here/rustflags_arm64.txt"
target=""
prev=""
for arg in "$@"; do
    if [ "$prev" = "--target" ]; then
        target="$arg"
    fi
    prev="$arg"
done
exe="$PWD/target/$target/release/coin_rush.exe"
mkdir -p "$(dirname "$exe")"
printf 'MZ-FAKE-PE-PAYLOAD-%s' "$target" > "$exe"
printf '{"reason":"compiler-artifact","target":{"name":"coin_rush","kind":["bin"]},"executable":"%s"}\n' "$exe"
"#;

fn read_u16(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes(bytes[at..at + 2].try_into().unwrap())
}

fn read_u32(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn read_zip_entries(path: &Path) -> BTreeMap<String, Vec<u8>> {
    let bytes = std::fs::read(path).unwrap();
    let eocd = bytes.len() - 22;
    assert_eq!(read_u32(&bytes, eocd), 0x0605_4b50);
    let count = read_u16(&bytes, eocd + 10) as usize;
    let mut cd_pos = read_u32(&bytes, eocd + 16) as usize;
    let mut out = BTreeMap::new();
    for _ in 0..count {
        assert_eq!(read_u32(&bytes, cd_pos), 0x0201_4b50);
        let method = read_u16(&bytes, cd_pos + 10);
        let comp_size = read_u32(&bytes, cd_pos + 20) as usize;
        let name_len = read_u16(&bytes, cd_pos + 28) as usize;
        let extra_len = read_u16(&bytes, cd_pos + 30) as usize;
        let comment_len = read_u16(&bytes, cd_pos + 32) as usize;
        let local_offset = read_u32(&bytes, cd_pos + 42) as usize;
        let name = std::str::from_utf8(&bytes[cd_pos + 46..cd_pos + 46 + name_len])
            .unwrap()
            .to_string();
        cd_pos += 46 + name_len + extra_len + comment_len;

        let local_name_len = read_u16(&bytes, local_offset + 26) as usize;
        let local_extra_len = read_u16(&bytes, local_offset + 28) as usize;
        let start = local_offset + 30 + local_name_len + local_extra_len;
        let payload = &bytes[start..start + comp_size];
        let data = match method {
            0 => payload.to_vec(),
            8 => miniz_oxide::inflate::decompress_to_vec(payload).unwrap(),
            other => panic!("unexpected zip method {other}"),
        };
        out.insert(name, data);
    }
    out
}

#[test]
fn the_windows_builder_conforms() {
    let game = sample_game("conforms", "");
    let llvm = fake_llvm_dir(&game.root);
    let fake_xwin = game.root.join("target/tools/cargo-xwin");
    std::fs::create_dir_all(fake_xwin.parent().unwrap()).unwrap();
    std::fs::write(&fake_xwin, "").unwrap();
    let builder = Windows::with_tools(Tools {
        host_os: "macos",
        cargo: "cargo".into(),
        cargo_xwin: fake_xwin,
        llvm_bin: Some(llvm),
        target_installed: Some(target_present),
    });
    assert_eq!(builder.platform(), "windows");
    conformance::check(&builder, &game).unwrap();
    let _ = std::fs::remove_dir_all(&game.root);
}

#[test]
fn cross_host_needs_checks_target_cargo_xwin_and_llvm() {
    let game = sample_game("cross-needs", "");
    let release = game.release(false).unwrap();
    let builder = Windows::with_tools(Tools {
        host_os: "macos",
        cargo: "cargo".into(),
        cargo_xwin: game.root.join("target/missing/cargo-xwin"),
        llvm_bin: None,
        target_installed: Some(target_missing),
    });
    let needs = builder.needs(&game, &release);
    assert_eq!(
        needs.len(),
        3,
        "expected target, cargo-xwin, llvm: {needs:?}"
    );
    assert!(
        needs
            .iter()
            .any(|n| n.what.contains("x86_64-pc-windows-msvc")
                && n.fix.contains("rustup target add"))
    );
    assert!(
        needs
            .iter()
            .any(|n| n.what.contains("cargo-xwin") && n.fix.contains("cargo install cargo-xwin"))
    );
    assert!(needs.iter().any(|n| {
        n.what.contains("lld-link")
            && n.what.contains("clang-cl")
            && n.fix.contains("brew install llvm")
    }));

    // Linux cross host should suggest distro package manager instead of Homebrew.
    let linux_host = Windows::with_tools(Tools {
        host_os: "linux",
        cargo: "cargo".into(),
        cargo_xwin: game.root.join("target/missing/cargo-xwin"),
        llvm_bin: None,
        target_installed: Some(target_present),
    });
    let linux_needs = linux_host.needs(&game, &release);
    assert!(linux_needs.iter().any(|n| {
        n.what.contains("lld-link") && n.fix.contains("lld") && n.fix.contains("clang")
    }));

    let _ = std::fs::remove_dir_all(&game.root);
}

#[test]
fn native_windows_host_only_needs_rust_target() {
    let game = sample_game("native-needs", "");
    let release = game.release(false).unwrap();
    let present = Windows::with_tools(Tools {
        host_os: "windows",
        cargo: "cargo".into(),
        cargo_xwin: game.root.join("target/missing/cargo-xwin"),
        llvm_bin: None,
        target_installed: Some(target_present),
    });
    assert!(
        present.needs(&game, &release).is_empty(),
        "native Windows host must not require cargo-xwin or llvm"
    );

    let missing = Windows::with_tools(Tools {
        host_os: "windows",
        cargo: "cargo".into(),
        cargo_xwin: game.root.join("target/missing/cargo-xwin"),
        llvm_bin: None,
        target_installed: Some(target_missing),
    });
    let needs = missing.needs(&game, &release);
    assert_eq!(needs.len(), 1);
    assert!(needs[0].what.contains("x86_64-pc-windows-msvc"));
    let _ = std::fs::remove_dir_all(&game.root);
}

#[test]
fn invalid_metadata_is_refused_in_needs_and_prepare() {
    let cases = [
        ("empty-targets", "windows_targets = []\n", "windows_targets"),
        (
            "bad-target",
            "windows_targets = [\"x86_64-pc-windows-gnu\"]\n",
            "windows_targets",
        ),
        (
            "dup-target",
            "windows_targets = [\"x86_64-pc-windows-msvc\", \"x86_64-pc-windows-msvc\"]\n",
            "windows_targets",
        ),
        (
            "non-array-targets",
            "windows_targets = \"x86_64-pc-windows-msvc\"\n",
            "windows_targets",
        ),
        (
            "bad-console",
            "windows_console = \"yes\"\n",
            "windows_console",
        ),
        ("bad-crt", "windows_crt = \"bogus\"\n", "windows_crt"),
        ("non-string-crt", "windows_crt = 42\n", "windows_crt"),
    ];
    for (label, settings, expected_key) in cases {
        let game = sample_game(label, settings);
        let release = game.release(false).unwrap();
        let builder = Windows::with_tools(Tools {
            host_os: "windows",
            cargo: "cargo".into(),
            cargo_xwin: "cargo-xwin".into(),
            llvm_bin: None,
            target_installed: Some(target_present),
        });
        let needs = builder.needs(&game, &release);
        assert!(
            needs.iter().any(|n| n.what.contains(expected_key)),
            "{label}: expected need mentioning {expected_key}, got {needs:?}"
        );
        let err = builder.prepare(&game, &release).unwrap_err().to_string();
        assert!(
            err.contains(expected_key),
            "{label}: expected prepare error mentioning {expected_key}, got {err}"
        );
        let _ = std::fs::remove_dir_all(&game.root);
    }
}

#[test]
fn merged_rustflags_preserves_existing_and_toggles_console_and_crt() {
    assert_eq!(
        rustflags_env_key("x86_64-pc-windows-msvc"),
        "CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS"
    );
    assert_eq!(
        rustflags_env_key("aarch64-pc-windows-msvc"),
        "CARGO_TARGET_AARCH64_PC_WINDOWS_MSVC_RUSTFLAGS"
    );
    assert_eq!(
        merged_rustflags(Some("-C lto"), false, true).as_deref(),
        Some(
            "-C lto -C target-feature=+crt-static -C link-arg=/SUBSYSTEM:WINDOWS -C link-arg=/ENTRY:mainCRTStartup"
        )
    );
    assert_eq!(
        merged_rustflags(None, true, true).as_deref(),
        Some("-C target-feature=+crt-static")
    );
    assert_eq!(
        merged_rustflags(Some("-C lto"), true, false).as_deref(),
        Some("-C lto")
    );
    assert_eq!(merged_rustflags(None, true, false), None);
}

#[test]
fn cross_build_packages_zip_with_version_gui_subsystem_static_crt_and_llvm_path() {
    if !cfg!(unix) {
        return;
    }
    let game = sample_game("cross-build", "");
    let release = game.release(false).unwrap();
    let tools_dir = game.root.join("target/mock-tools");
    let mock_cargo = tools_dir.join("cargo");
    let mock_xwin = tools_dir.join("cargo-xwin");
    make_executable(&mock_cargo, MOCK_CARGO);
    make_executable(&mock_xwin, "#!/bin/sh\nexit 0\n");
    let llvm = fake_llvm_dir(&game.root);

    let builder = Windows::with_tools(Tools {
        host_os: "macos",
        cargo: mock_cargo,
        cargo_xwin: mock_xwin,
        llvm_bin: Some(llvm.clone()),
        target_installed: Some(target_present),
    });

    let out = game.root.join("out");
    std::fs::create_dir_all(&out).unwrap();
    let artifacts = builder.build(&game, &release, &out).unwrap();
    assert_eq!(artifacts.len(), 1);
    assert_eq!(
        artifacts[0].path,
        PathBuf::from("CoinRush-1.0.0-1-windows-x86_64.zip")
    );
    assert_eq!(artifacts[0].kind, "zip");
    assert_eq!(artifacts[0].signing, Signing::NotNeeded);

    let args = std::fs::read_to_string(tools_dir.join("args.txt")).unwrap();
    assert_eq!(
        args.trim(),
        "xwin build --locked --release -p coin_rush --bin coin_rush --target x86_64-pc-windows-msvc --message-format=json-render-diagnostics"
    );

    let recorded_path = std::fs::read_to_string(tools_dir.join("path.txt")).unwrap();
    let first_path = std::env::split_paths(recorded_path.trim()).next().unwrap();
    assert_eq!(first_path, llvm, "llvm_bin must be prepended to PATH");

    let flags = std::fs::read_to_string(tools_dir.join("rustflags_x64.txt")).unwrap();
    assert!(flags.contains("-C target-feature=+crt-static"), "{flags}");
    assert!(flags.contains("-C link-arg=/SUBSYSTEM:WINDOWS"), "{flags}");
    assert!(
        flags.contains("-C link-arg=/ENTRY:mainCRTStartup"),
        "{flags}"
    );

    let zip_entries = read_zip_entries(&out.join(&artifacts[0].path));
    assert_eq!(
        zip_entries
            .get("CoinRush-1.0.0-1-windows-x86_64/coin_rush.exe")
            .unwrap(),
        b"MZ-FAKE-PE-PAYLOAD-x86_64-pc-windows-msvc"
    );
    let version_bytes = zip_entries
        .get("CoinRush-1.0.0-1-windows-x86_64/version.json")
        .unwrap();
    let version_json: serde_json::Value = serde_json::from_slice(version_bytes).unwrap();
    assert_eq!(
        version_json,
        serde_json::json!({
            "version": "1.0.0",
            "build": 1,
            "target": "x86_64-pc-windows-msvc"
        })
    );

    let _ = std::fs::remove_dir_all(&game.root);
}

#[test]
fn console_and_dynamic_crt_settings_toggle_rustflags() {
    if !cfg!(unix) {
        return;
    }
    let game = sample_game(
        "console-dynamic",
        "windows_console = true\nwindows_crt = \"dynamic\"\n",
    );
    let release = game.release(false).unwrap();
    let tools_dir = game.root.join("target/mock-tools");
    let mock_cargo = tools_dir.join("cargo");
    make_executable(&mock_cargo, MOCK_CARGO);

    let builder = Windows::with_tools(Tools {
        host_os: "windows",
        cargo: mock_cargo,
        cargo_xwin: "cargo-xwin".into(),
        llvm_bin: None,
        target_installed: Some(target_present),
    });

    let out = game.root.join("out");
    std::fs::create_dir_all(&out).unwrap();
    builder.build(&game, &release, &out).unwrap();

    let args = std::fs::read_to_string(tools_dir.join("args.txt")).unwrap();
    assert!(
        args.starts_with("build --locked --release"),
        "native Windows build should invoke `cargo build`, got: {args}"
    );
    let flags = std::fs::read_to_string(tools_dir.join("rustflags_x64.txt")).unwrap();
    assert!(!flags.contains("/SUBSYSTEM:WINDOWS"), "{flags}");
    assert!(!flags.contains("+crt-static"), "{flags}");

    let _ = std::fs::remove_dir_all(&game.root);
}

#[test]
fn build_preserves_preexisting_target_rustflags_end_to_end() {
    if !cfg!(unix) {
        return;
    }
    if std::env::var_os("LINTERNA_WIN_TEST_RUSTFLAGS_CHILD").is_none() {
        let status = Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "build_preserves_preexisting_target_rustflags_end_to_end",
            ])
            .env("LINTERNA_WIN_TEST_RUSTFLAGS_CHILD", "1")
            .env("CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS", "-C lto")
            .status()
            .unwrap();
        assert!(status.success(), "child rustflags preservation test failed");
        return;
    }

    let game = sample_game("preserve-rustflags", "");
    let release = game.release(false).unwrap();
    let tools_dir = game.root.join("target/mock-tools");
    let mock_cargo = tools_dir.join("cargo");
    make_executable(&mock_cargo, MOCK_CARGO);

    let builder = Windows::with_tools(Tools {
        host_os: "windows",
        cargo: mock_cargo,
        cargo_xwin: "cargo-xwin".into(),
        llvm_bin: None,
        target_installed: Some(target_present),
    });

    let out = game.root.join("out");
    std::fs::create_dir_all(&out).unwrap();
    builder.build(&game, &release, &out).unwrap();

    let flags = std::fs::read_to_string(tools_dir.join("rustflags_x64.txt")).unwrap();
    assert!(flags.contains("-C lto"), "lost pre-existing flag: {flags}");
    assert!(flags.contains("-C target-feature=+crt-static"), "{flags}");
    assert!(flags.contains("-C link-arg=/SUBSYSTEM:WINDOWS"), "{flags}");
    assert!(
        flags.contains("-C link-arg=/ENTRY:mainCRTStartup"),
        "{flags}"
    );

    let _ = std::fs::remove_dir_all(&game.root);
}

#[test]
fn builds_both_x86_64_and_aarch64_when_configured() {
    if !cfg!(unix) {
        return;
    }
    let game = sample_game(
        "multi-target",
        "windows_targets = [\"x86_64-pc-windows-msvc\", \"aarch64-pc-windows-msvc\"]\n",
    );
    let release = game.release(false).unwrap();
    let tools_dir = game.root.join("target/mock-tools");
    let mock_cargo = tools_dir.join("cargo");
    make_executable(&mock_cargo, MOCK_CARGO);

    let builder = Windows::with_tools(Tools {
        host_os: "windows",
        cargo: mock_cargo,
        cargo_xwin: "cargo-xwin".into(),
        llvm_bin: None,
        target_installed: Some(target_present),
    });

    let out = game.root.join("out");
    std::fs::create_dir_all(&out).unwrap();
    let artifacts = builder.build(&game, &release, &out).unwrap();
    assert_eq!(artifacts.len(), 2);
    assert_eq!(
        artifacts[0].path,
        PathBuf::from("CoinRush-1.0.0-1-windows-x86_64.zip")
    );
    assert_eq!(
        artifacts[1].path,
        PathBuf::from("CoinRush-1.0.0-1-windows-aarch64.zip")
    );

    let arm64 = read_zip_entries(&out.join(&artifacts[1].path));
    assert_eq!(
        arm64
            .get("CoinRush-1.0.0-1-windows-aarch64/coin_rush.exe")
            .unwrap(),
        b"MZ-FAKE-PE-PAYLOAD-aarch64-pc-windows-msvc"
    );
    let ver: serde_json::Value = serde_json::from_slice(
        arm64
            .get("CoinRush-1.0.0-1-windows-aarch64/version.json")
            .unwrap(),
    )
    .unwrap();
    assert_eq!(ver["target"], "aarch64-pc-windows-msvc");

    let _ = std::fs::remove_dir_all(&game.root);
}
