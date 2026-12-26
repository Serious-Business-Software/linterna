//! Linux builder tests: conformance, Native vs Zig mode, explicit `linux_glibc`,
//! `PKG_CONFIG_*` isolation, and mock build packaging.

use build_linux::{Linux, Tools};
use builders::{Builder, GameInfo, Signing, conformance};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

fn sample_game(label: &str, settings: &str) -> GameInfo {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "build-linux-builder-{label}-{}-{n}",
        std::process::id()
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

fn write_script(dir: &Path, name: &str, body: &str) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, body).unwrap();
    let status = Command::new("chmod").arg("+x").arg(&path).status().unwrap();
    assert!(status.success(), "chmod +x failed");
    path
}

fn has_target(_: &Path, _: &str) -> bool {
    true
}

fn missing_target(_: &Path, _: &str) -> bool {
    false
}

fn read_tar_gz_entries(path: &Path) -> Vec<(String, u32, Vec<u8>)> {
    let gz = std::fs::read(path).unwrap();
    let tar = miniz_oxide::inflate::decompress_to_vec(&gz[10..gz.len() - 8]).unwrap();
    let mut entries = Vec::new();
    let mut offset = 0;
    while offset + 512 <= tar.len() {
        let header = &tar[offset..offset + 512];
        if header.iter().all(|&b| b == 0) {
            break;
        }
        let cstr = |s: &[u8]| {
            let end = s.iter().position(|&b| b == 0).unwrap_or(s.len());
            std::str::from_utf8(&s[..end]).unwrap().to_string()
        };
        let oct = |s: &[u8]| {
            let end = s
                .iter()
                .position(|&b| b == 0 || b == b' ')
                .unwrap_or(s.len());
            u64::from_str_radix(std::str::from_utf8(&s[..end]).unwrap().trim(), 8).unwrap()
        };
        let name = cstr(&header[0..100]);
        let prefix = cstr(&header[345..500]);
        let full = if prefix.is_empty() {
            name
        } else {
            format!("{prefix}/{name}")
        };
        let mode = oct(&header[100..108]) as u32;
        let size = oct(&header[124..136]) as usize;
        offset += 512;
        let bytes = tar[offset..offset + size].to_vec();
        offset += (size + 511) & !511;
        entries.push((full, mode, bytes));
    }
    entries
}

#[test]
fn the_linux_builder_conforms() {
    let game = sample_game("conforms", "");
    let builder = Linux::with_tools(Tools {
        host_os: "macos",
        host_arch: "aarch64",
        cargo: PathBuf::from("cargo"),
        zig: PathBuf::from("/nonexistent/zig"),
        cargo_zigbuild: PathBuf::from("/nonexistent/cargo-zigbuild"),
        pkg_config: None,
        target_installed: Some(missing_target),
    });
    conformance::check(&builder, &game).unwrap();
    let _ = std::fs::remove_dir_all(&game.root);
}

#[test]
fn cross_host_needs_checks_target_zig_cargo_zigbuild_and_pkg_config() {
    let game = sample_game("cross-needs", "");
    let builder = Linux::with_tools(Tools {
        host_os: "macos",
        host_arch: "aarch64",
        cargo: PathBuf::from("cargo"),
        zig: PathBuf::from("/nonexistent/zig"),
        cargo_zigbuild: PathBuf::from("/nonexistent/cargo-zigbuild"),
        pkg_config: None,
        target_installed: Some(missing_target),
    });
    let needs = builder.needs(&game, &game.release(false).unwrap());
    assert_eq!(needs.len(), 4, "expected 4 needs, got: {needs:?}");
    assert!(
        needs
            .iter()
            .any(|n| n.what.contains("x86_64-unknown-linux-gnu"))
    );
    assert!(
        needs
            .iter()
            .any(|n| n.what.contains("zig") && !n.what.contains("cargo-zigbuild"))
    );
    assert!(needs.iter().any(|n| n.what.contains("cargo-zigbuild")));
    assert!(needs.iter().any(|n| n.what.contains("pkg-config")));
    for need in &needs {
        assert!(!need.fix.trim().is_empty(), "empty fix for {need:?}");
    }
    let _ = std::fs::remove_dir_all(&game.root);
}

#[test]
fn native_linux_without_zig_checks_system_alsa_and_udev_when_glibc_unset() {
    if !cfg!(unix) {
        return;
    }
    let game = sample_game("native-needs", "");
    let tools_dir = game.root.join("target/mock-tools");
    let mock_pc_missing_alsa = write_script(
        &tools_dir,
        "pkg-config-missing-alsa",
        "#!/bin/sh\n[ \"$1\" = \"--exists\" ] && [ \"$2\" = \"libudev\" ]\n",
    );
    let builder = Linux::with_tools(Tools {
        host_os: "linux",
        host_arch: "x86_64",
        cargo: PathBuf::from("cargo"),
        zig: PathBuf::from("/nonexistent/zig"),
        cargo_zigbuild: PathBuf::from("/nonexistent/cargo-zigbuild"),
        pkg_config: Some(mock_pc_missing_alsa),
        target_installed: Some(has_target),
    });
    let needs = builder.needs(&game, &game.release(false).unwrap());
    assert_eq!(needs.len(), 1, "expected only alsa need, got: {needs:?}");
    assert!(needs[0].what.contains("alsa"), "{needs:?}");
    assert!(!needs.iter().any(|n| n.what.contains("cargo-zigbuild")));

    let mock_pc_ok = write_script(&tools_dir, "pkg-config-ok", "#!/bin/sh\nexit 0\n");
    let ok_builder = Linux::with_tools(Tools {
        host_os: "linux",
        host_arch: "x86_64",
        cargo: PathBuf::from("cargo"),
        zig: PathBuf::from("/nonexistent/zig"),
        cargo_zigbuild: PathBuf::from("/nonexistent/cargo-zigbuild"),
        pkg_config: Some(mock_pc_ok),
        target_installed: Some(has_target),
    });
    assert!(
        ok_builder
            .needs(&game, &game.release(false).unwrap())
            .is_empty()
    );
    let _ = std::fs::remove_dir_all(&game.root);
}

#[test]
fn explicit_linux_glibc_on_native_linux_requires_zig_mode() {
    if !cfg!(unix) {
        return;
    }
    let game = sample_game("explicit-glibc", "linux_glibc = \"2.28\"\n");
    let tools_dir = game.root.join("target/mock-tools");
    let mock_pc = write_script(&tools_dir, "pkg-config", "#!/bin/sh\nexit 0\n");
    let builder = Linux::with_tools(Tools {
        host_os: "linux",
        host_arch: "x86_64",
        cargo: PathBuf::from("cargo"),
        zig: PathBuf::from("/nonexistent/zig"),
        cargo_zigbuild: PathBuf::from("/nonexistent/cargo-zigbuild"),
        pkg_config: Some(mock_pc),
        target_installed: Some(has_target),
    });
    let needs = builder.needs(&game, &game.release(false).unwrap());
    assert!(
        needs
            .iter()
            .any(|n| n.what.contains("zig") && !n.what.contains("cargo-zigbuild")),
        "explicit linux_glibc must require zig: {needs:?}"
    );
    assert!(
        needs.iter().any(|n| n.what.contains("cargo-zigbuild")),
        "explicit linux_glibc must require cargo-zigbuild: {needs:?}"
    );
    let _ = std::fs::remove_dir_all(&game.root);
}

#[test]
fn invalid_metadata_is_refused_in_needs_and_prepare() {
    let builder = Linux::with_tools(Tools {
        host_os: "linux",
        host_arch: "x86_64",
        cargo: PathBuf::from("cargo"),
        zig: PathBuf::from("/nonexistent/zig"),
        cargo_zigbuild: PathBuf::from("/nonexistent/cargo-zigbuild"),
        pkg_config: None,
        target_installed: Some(has_target),
    });
    for (label, settings, expected_key) in [
        ("empty-targets", "linux_targets = []\n", "linux_targets"),
        (
            "bad-target",
            "linux_targets = [\"mips-unknown-linux-gnu\"]\n",
            "linux_targets",
        ),
        (
            "dup-target",
            "linux_targets = [\"x86_64-unknown-linux-gnu\", \"x86_64-unknown-linux-gnu\"]\n",
            "linux_targets",
        ),
        (
            "non-array",
            "linux_targets = \"x86_64-unknown-linux-gnu\"\n",
            "linux_targets",
        ),
        ("bad-glibc-str", "linux_glibc = \"abc\"\n", "linux_glibc"),
        ("old-glibc", "linux_glibc = \"2.16\"\n", "linux_glibc"),
        ("non-str-glibc", "linux_glibc = 228\n", "linux_glibc"),
    ] {
        let game = sample_game(label, settings);
        let release = game.release(false).unwrap();
        let needs = builder.needs(&game, &release);
        assert_eq!(needs.len(), 1, "{label}: {needs:?}");
        assert!(needs[0].what.contains(expected_key), "{label}: {needs:?}");
        let err = builder.prepare(&game, &release).unwrap_err();
        assert!(err.to_string().contains(expected_key), "{label}: {err}");
        let _ = std::fs::remove_dir_all(&game.root);
    }
}

#[test]
fn zig_cross_build_isolates_pkg_config_and_packages_tar_gz_with_version_and_0755_mode() {
    if !cfg!(unix) {
        return;
    }
    // Re-exec self with hostile host PKG_CONFIG_* vars so we test env scrubbing without unsafe set_var.
    if std::env::var_os("BUILD_LINUX_TEST_CHILD").is_none() {
        let exe = std::env::current_exe().unwrap();
        let output = Command::new(exe)
            .args([
                "--exact",
                "zig_cross_build_isolates_pkg_config_and_packages_tar_gz_with_version_and_0755_mode",
                "--nocapture",
            ])
            .env("BUILD_LINUX_TEST_CHILD", "1")
            .env("PKG_CONFIG_PATH", "/host/bad")
            .env("PKG_CONFIG_PATH_x86_64_unknown_linux_gnu", "/host/bad-target")
            .env("PKG_CONFIG_SYSROOT_DIR", "/host/bad-sysroot")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "child test failed:\nstdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }

    assert_eq!(std::env::var("PKG_CONFIG_PATH").unwrap(), "/host/bad");
    assert_eq!(
        std::env::var("PKG_CONFIG_SYSROOT_DIR").unwrap(),
        "/host/bad-sysroot"
    );

    let game = sample_game("zig-build", "");
    let tools_dir = game.root.join("target/mock-tools");
    let mock_zig = write_script(
        &tools_dir,
        "zig",
        r#"#!/bin/sh
set -eu
out=""
while [ $# -gt 0 ]; do
    if [ "$1" = "-o" ]; then out="$2"; shift 2; continue; fi
    shift
done
printf 'ELF-STUB' > "$out"
"#,
    );
    let mock_zigbuild = write_script(&tools_dir, "cargo-zigbuild", "#!/bin/sh\nexit 0\n");
    let mock_pc = write_script(&tools_dir, "pkg-config", "#!/bin/sh\nexit 0\n");
    let mock_cargo = write_script(
        &tools_dir,
        "cargo",
        r#"#!/bin/sh
set -eu
here=$(dirname "$0")
printf '%s\n' "$*" > "$here/cargo-args.txt"
{
    printf 'PKG_CONFIG=%s\n' "${PKG_CONFIG:-<unset>}"
    printf 'PKG_CONFIG_ALLOW_CROSS=%s\n' "${PKG_CONFIG_ALLOW_CROSS:-<unset>}"
    printf 'PKG_CONFIG_LIBDIR_x86_64_unknown_linux_gnu=%s\n' "${PKG_CONFIG_LIBDIR_x86_64_unknown_linux_gnu:-<unset>}"
    printf 'PKG_CONFIG_PATH=%s\n' "${PKG_CONFIG_PATH:-<unset>}"
    printf 'PKG_CONFIG_PATH_x86_64_unknown_linux_gnu=%s\n' "${PKG_CONFIG_PATH_x86_64_unknown_linux_gnu:-<unset>}"
    printf 'PKG_CONFIG_SYSROOT_DIR=%s\n' "${PKG_CONFIG_SYSROOT_DIR:-<unset>}"
} > "$here/cargo-env.txt"
bin="$PWD/target/x86_64-unknown-linux-gnu/release/coin_rush"
mkdir -p "$(dirname "$bin")"
printf '\177ELF-MOCK-BIN' > "$bin"
printf '{"reason":"compiler-artifact","target":{"name":"coin_rush","kind":["bin"]},"executable":"%s"}\n' "$bin"
"#,
    );

    let builder = Linux::with_tools(Tools {
        host_os: "macos",
        host_arch: "aarch64",
        cargo: mock_cargo,
        zig: mock_zig,
        cargo_zigbuild: mock_zigbuild,
        pkg_config: Some(mock_pc.clone()),
        target_installed: Some(has_target),
    });

    let release = game.release(false).unwrap();
    let out = game.root.join("out");
    std::fs::create_dir_all(&out).unwrap();
    let artifacts = builder.build(&game, &release, &out).unwrap();

    assert_eq!(artifacts.len(), 1);
    assert_eq!(
        artifacts[0].path,
        PathBuf::from("CoinRush-1.0.0-1-linux-x86_64.tar.gz")
    );
    assert_eq!(artifacts[0].kind, "tar.gz");
    assert_eq!(artifacts[0].signing, Signing::NotNeeded);

    let args = std::fs::read_to_string(tools_dir.join("cargo-args.txt")).unwrap();
    assert_eq!(
        args.trim(),
        "zigbuild --locked --release -p coin_rush --bin coin_rush --target x86_64-unknown-linux-gnu.2.28 --message-format=json-render-diagnostics"
    );

    let env_log = std::fs::read_to_string(tools_dir.join("cargo-env.txt")).unwrap();
    let expected_pc_dir = game
        .root
        .join("target/linterna-linux-sysroot/x86_64-unknown-linux-gnu/pkgconfig");
    assert!(env_log.contains(&format!("PKG_CONFIG={}\n", mock_pc.display())));
    assert!(env_log.contains("PKG_CONFIG_ALLOW_CROSS=1\n"));
    assert!(env_log.contains(&format!(
        "PKG_CONFIG_LIBDIR_x86_64_unknown_linux_gnu={}\n",
        expected_pc_dir.display()
    )));
    assert!(env_log.contains("PKG_CONFIG_PATH=<unset>\n"), "{env_log}");
    assert!(
        env_log.contains("PKG_CONFIG_PATH_x86_64_unknown_linux_gnu=<unset>\n"),
        "{env_log}"
    );
    assert!(
        env_log.contains("PKG_CONFIG_SYSROOT_DIR=<unset>\n"),
        "{env_log}"
    );

    let entries = read_tar_gz_entries(&out.join(&artifacts[0].path));
    assert_eq!(entries.len(), 2);
    assert_eq!(entries[0].0, "CoinRush-1.0.0-1-linux-x86_64/coin_rush");
    assert_eq!(entries[0].1, 0o755);
    assert_eq!(entries[0].2, b"\x7fELF-MOCK-BIN");
    assert_eq!(entries[1].0, "CoinRush-1.0.0-1-linux-x86_64/version.json");
    assert_eq!(entries[1].1, 0o644);
    let version_json: serde_json::Value = serde_json::from_slice(&entries[1].2).unwrap();
    assert_eq!(version_json["version"], "1.0.0");
    assert_eq!(version_json["build"], 1);
    assert_eq!(version_json["target"], "x86_64-unknown-linux-gnu");

    let _ = std::fs::remove_dir_all(&game.root);
}

#[test]
fn native_linux_build_uses_cargo_build_without_glibc_suffix() {
    if !cfg!(unix) {
        return;
    }
    let game = sample_game("native-build", "");
    let tools_dir = game.root.join("target/mock-tools");
    let mock_pc = write_script(&tools_dir, "pkg-config", "#!/bin/sh\nexit 0\n");
    let mock_cargo = write_script(
        &tools_dir,
        "cargo",
        r#"#!/bin/sh
set -eu
here=$(dirname "$0")
printf '%s\n' "$*" > "$here/cargo-args.txt"
bin="$PWD/target/x86_64-unknown-linux-gnu/release/coin_rush"
mkdir -p "$(dirname "$bin")"
printf '\177ELF-NATIVE' > "$bin"
printf '{"reason":"compiler-artifact","target":{"name":"coin_rush","kind":["bin"]},"executable":"%s"}\n' "$bin"
"#,
    );

    let builder = Linux::with_tools(Tools {
        host_os: "linux",
        host_arch: "x86_64",
        cargo: mock_cargo,
        zig: PathBuf::from("/nonexistent/zig"),
        cargo_zigbuild: PathBuf::from("/nonexistent/cargo-zigbuild"),
        pkg_config: Some(mock_pc),
        target_installed: Some(has_target),
    });

    let release = game.release(false).unwrap();
    let out = game.root.join("out");
    std::fs::create_dir_all(&out).unwrap();
    let artifacts = builder.build(&game, &release, &out).unwrap();
    assert_eq!(artifacts.len(), 1);
    let args = std::fs::read_to_string(tools_dir.join("cargo-args.txt")).unwrap();
    assert_eq!(
        args.trim(),
        "build --locked --release -p coin_rush --bin coin_rush --target x86_64-unknown-linux-gnu --message-format=json-render-diagnostics"
    );

    let _ = std::fs::remove_dir_all(&game.root);
}
