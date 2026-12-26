//! ABI-versioned libasound / libudev link-stub sysroot generator tests.

use build_linux::sysroot::{ALSA_SYM, UDEV_SYM, ensure, render_stub_c, render_version_script};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

fn temp_dir(label: &str) -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let n = NEXT.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "build-linux-sysroot-{label}-{}-{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn write_script(dir: &Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, body).unwrap();
    let status = Command::new("chmod").arg("+x").arg(&path).status().unwrap();
    assert!(status.success(), "chmod +x failed");
    path
}

#[test]
fn alsa_and_udev_symbol_tables_render_valid_c_and_gnu_version_scripts() {
    let alsa_c = render_stub_c(ALSA_SYM).unwrap();
    let alsa_map = render_version_script(ALSA_SYM).unwrap();
    assert!(alsa_c.contains("void snd_pcm_open(void) {}\n"));
    assert!(alsa_c.contains("void snd_pcm_hw_params_set_rate_near(void) {}\n"));
    assert!(alsa_c.contains("void snd_pcm_sw_params_get_avail_min(void) {}\n"));
    assert!(alsa_c.contains("void snd_pcm_status_get_htstamp(void) {}\n"));
    assert!(alsa_c.contains("void snd_dlopen(void) {}\n"));

    assert!(alsa_map.contains("ALSA_0.9 {\n  global:\n"));
    assert!(alsa_map.contains("  local:\n    *;\n};\n"));
    assert!(alsa_map.contains("ALSA_0.9.0rc4 {\n  global:\n"));
    assert!(alsa_map.contains("} ALSA_0.9;\n"));
    assert!(alsa_map.contains("ALSA_0.9.0rc8 {\n  global:\n"));
    assert!(alsa_map.contains("} ALSA_0.9.0rc4;\n"));

    let rc4_start = alsa_map.find("ALSA_0.9.0rc4 {").unwrap();
    let rc4_end = alsa_map[rc4_start..].find("} ALSA_0.9;").unwrap() + rc4_start;
    let rc4_block = &alsa_map[rc4_start..rc4_end];
    assert!(rc4_block.contains("    snd_pcm_hw_params_set_rate_near;\n"));
    assert!(rc4_block.contains("    snd_pcm_hw_params_get_period_size;\n"));
    assert!(rc4_block.contains("    snd_pcm_sw_params_get_avail_min;\n"));

    let rc8_start = alsa_map.find("ALSA_0.9.0rc8 {").unwrap();
    let rc8_end = alsa_map[rc8_start..].find("} ALSA_0.9.0rc4;").unwrap() + rc8_start;
    let rc8_block = &alsa_map[rc8_start..rc8_end];
    assert!(rc8_block.contains("    snd_pcm_status_get_htstamp;\n"));
    assert!(rc8_block.contains("    snd_pcm_status_get_trigger_htstamp;\n"));
    assert!(rc8_block.contains("    snd_pcm_forward;\n"));

    let udev_c = render_stub_c(UDEV_SYM).unwrap();
    let udev_map = render_version_script(UDEV_SYM).unwrap();
    assert!(udev_c.contains("void udev_new(void) {}\n"));
    assert!(udev_c.contains("void udev_device_new_from_device_id(void) {}\n"));
    assert!(udev_c.contains("void udev_hwdb_new(void) {}\n"));
    assert!(udev_c.contains("void udev_device_set_sysattr_value(void) {}\n"));
    assert!(udev_c.contains("void udev_queue_flush(void) {}\n"));
    assert!(udev_c.contains("void udev_device_has_current_tag(void) {}\n"));

    assert!(udev_map.contains("LIBUDEV_183 {\n  global:\n"));
    assert!(udev_map.contains("    udev_new;\n"));
    assert!(udev_map.contains(
        "LIBUDEV_189 {\n  global:\n    udev_device_new_from_device_id;\n} LIBUDEV_183;\n"
    ));
    assert!(udev_map.contains("LIBUDEV_196 {\n  global:\n"));
    assert!(udev_map.contains("} LIBUDEV_189;\n"));
    assert!(udev_map.contains(
        "LIBUDEV_199 {\n  global:\n    udev_device_set_sysattr_value;\n} LIBUDEV_196;\n"
    ));
    assert!(udev_map.contains("LIBUDEV_215 {\n  global:\n"));
    assert!(udev_map.contains("} LIBUDEV_199;\n"));
    assert!(udev_map.contains("LIBUDEV_247 {\n  global:\n"));
    assert!(udev_map.contains("} LIBUDEV_215;\n"));
}

#[test]
fn invalid_symbol_tables_are_rejected() {
    for bad in [
        "",
        "# comment only\n\n",
        "ONLY_ONE_COL\n",
        "V1 sym extra\n",
        "V1 bad-symbol\n",
        "V1 dup_sym\nV2 dup_sym\n",
    ] {
        assert!(render_stub_c(bad).is_err(), "expected error for {bad:?}");
        assert!(
            render_version_script(bad).is_err(),
            "expected error for {bad:?}"
        );
    }
}

#[test]
fn ensure_invokes_zig_cc_writes_pc_files_copies_sonames_and_skips_when_cached() {
    if !cfg!(unix) {
        return;
    }
    let root = temp_dir("ensure");
    let target_dir = root.join("target");
    let tools_dir = root.join("tools");
    std::fs::create_dir_all(&tools_dir).unwrap();

    let mock_zig = write_script(
        &tools_dir,
        "zig",
        r#"#!/bin/sh
set -eu
here=$(dirname "$0")
printf '%s\n' "$*" >> "$here/calls.txt"
out=""
while [ $# -gt 0 ]; do
    if [ "$1" = "-o" ]; then
        out="$2"
        shift 2
        continue
    fi
    shift
done
printf 'FAKE-ELF:%s\n' "$(basename "$out")" > "$out"
"#,
    );

    let sysroot = ensure(&target_dir, "x86_64-unknown-linux-gnu", &mock_zig).unwrap();
    assert_eq!(
        sysroot.root,
        target_dir.join("linterna-linux-sysroot/x86_64-unknown-linux-gnu")
    );
    assert_eq!(sysroot.lib_dir, sysroot.root.join("lib"));
    assert_eq!(sysroot.pkgconfig_dir, sysroot.root.join("pkgconfig"));

    let calls = std::fs::read_to_string(tools_dir.join("calls.txt")).unwrap();
    let lines: Vec<&str> = calls.lines().collect();
    assert_eq!(lines.len(), 2, "expected 2 zig cc calls, got:\n{calls}");
    assert!(
        lines[0].contains(
            "cc -target x86_64-linux-gnu -shared -Wl,--soname=libasound.so.2 -Wl,--version-script="
        ),
        "unexpected alsa call: {}",
        lines[0]
    );
    assert!(
        lines[1].contains(
            "cc -target x86_64-linux-gnu -shared -Wl,--soname=libudev.so.1 -Wl,--version-script="
        ),
        "unexpected udev call: {}",
        lines[1]
    );

    for (versioned, plain) in [
        ("libasound.so.2", "libasound.so"),
        ("libudev.so.1", "libudev.so"),
    ] {
        let v_path = sysroot.lib_dir.join(versioned);
        let p_path = sysroot.lib_dir.join(plain);
        assert!(v_path.is_file(), "missing {}", v_path.display());
        let meta = std::fs::symlink_metadata(&p_path).unwrap();
        assert!(
            meta.is_file() && !meta.file_type().is_symlink(),
            "{plain} must be a regular copy, not a symlink"
        );
        assert_eq!(
            std::fs::read(&v_path).unwrap(),
            std::fs::read(&p_path).unwrap()
        );
    }

    let alsa_pc = std::fs::read_to_string(sysroot.pkgconfig_dir.join("alsa.pc")).unwrap();
    let udev_pc = std::fs::read_to_string(sysroot.pkgconfig_dir.join("libudev.pc")).unwrap();
    assert!(alsa_pc.contains("Version: 1.2.8"));
    assert!(alsa_pc.contains("Libs: -L${libdir} -lasound"));
    assert!(
        !alsa_pc.contains('\\'),
        "alsa.pc must use forward slashes:\n{alsa_pc}"
    );
    assert!(udev_pc.contains("Version: 252"));
    assert!(udev_pc.contains("Libs: -L${libdir} -ludev"));
    assert!(
        !udev_pc.contains('\\'),
        "libudev.pc must use forward slashes:\n{udev_pc}"
    );

    // Second call hits the cache stamp and does not invoke zig again.
    let again = ensure(&target_dir, "x86_64-unknown-linux-gnu", &mock_zig).unwrap();
    assert_eq!(again.root, sysroot.root);
    let calls_after = std::fs::read_to_string(tools_dir.join("calls.txt")).unwrap();
    assert_eq!(
        calls_after.lines().count(),
        2,
        "cache hit must not rerun zig"
    );

    // Removing an output invalidates the cache and regenerates cleanly.
    std::fs::remove_file(sysroot.lib_dir.join("libasound.so")).unwrap();
    ensure(&target_dir, "x86_64-unknown-linux-gnu", &mock_zig).unwrap();
    let calls_rebuilt = std::fs::read_to_string(tools_dir.join("calls.txt")).unwrap();
    assert_eq!(calls_rebuilt.lines().count(), 4);
    assert!(sysroot.lib_dir.join("libasound.so").is_file());

    // Unsupported target is refused.
    assert!(ensure(&target_dir, "riscv64gc-unknown-linux-gnu", &mock_zig).is_err());

    let _ = std::fs::remove_dir_all(&root);
}
