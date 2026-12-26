//! Synthesized, cached, ABI-versioned `libasound.so.2` and `libudev.so.1` link stubs for Linux cross-compilation.

use anyhow::{Context, Result, bail, ensure};
use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Authoritative `libasound.so.2` (ALSA 1.2.8) ELF symbol version table.
pub const ALSA_SYM: &str = include_str!("../assets/alsa.sym");
/// Authoritative `libudev.so.1` (systemd 252) ELF symbol version table.
pub const UDEV_SYM: &str = include_str!("../assets/udev.sym");

/// Directories of a synthesized Linux link-stub sysroot for one target triple.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sysroot {
    pub root: PathBuf,
    pub lib_dir: PathBuf,
    pub pkgconfig_dir: PathBuf,
}

/// Renders C stub definitions (`void <sym>(void) {}`) for every symbol in `table`.
pub fn render_stub_c(table: &str) -> Result<String> {
    let groups = parse_table(table)?;
    let mut out =
        String::from("/* Synthesized ABI link stub for Linterna Linux cross-compilation. */\n");
    for (_, symbols) in groups {
        for sym in symbols {
            let _ = writeln!(out, "void {sym}(void) {{}}");
        }
    }
    Ok(out)
}

/// Renders a GNU linker `--version-script` assigning every symbol in `table` to its declared ELF version node.
pub fn render_version_script(table: &str) -> Result<String> {
    let groups = parse_table(table)?;
    let mut out = String::new();
    let mut prev: Option<&str> = None;
    for (version, symbols) in &groups {
        let _ = writeln!(out, "{version} {{");
        out.push_str("  global:\n");
        for sym in symbols {
            let _ = writeln!(out, "    {sym};");
        }
        match prev {
            None => out.push_str("  local:\n    *;\n};\n"),
            Some(parent) => {
                let _ = writeln!(out, "}} {parent};");
            }
        }
        prev = Some(version.as_str());
    }
    Ok(out)
}

/// Ensures cached ABI-versioned `libasound.so.2` and `libudev.so.1` link stubs and `.pc` files exist for `target`.
pub fn ensure(target_dir: &Path, target: &str, zig: &Path) -> Result<Sysroot> {
    let zig_triple = zig_target(target)?;
    let root = target_dir.join("linterna-linux-sysroot").join(target);
    let lib_dir = root.join("lib");
    let pkgconfig_dir = root.join("pkgconfig");
    fs::create_dir_all(&lib_dir)
        .with_context(|| format!("creating sysroot lib dir {}", lib_dir.display()))?;
    fs::create_dir_all(&pkgconfig_dir)
        .with_context(|| format!("creating sysroot pkgconfig dir {}", pkgconfig_dir.display()))?;

    let prefix = pc_prefix(&root);
    let stamp = compute_stamp(target, &prefix);
    let stamp_path = root.join(".stamp");
    let expected = [
        lib_dir.join("libasound.so.2"),
        lib_dir.join("libasound.so"),
        lib_dir.join("libudev.so.1"),
        lib_dir.join("libudev.so"),
        pkgconfig_dir.join("alsa.pc"),
        pkgconfig_dir.join("libudev.pc"),
    ];
    let cached = fs::read_to_string(&stamp_path).ok().as_deref() == Some(stamp.as_str())
        && expected.iter().all(|path| path.is_file());
    if cached {
        return Ok(Sysroot {
            root,
            lib_dir,
            pkgconfig_dir,
        });
    }

    build_stub(
        &root,
        &lib_dir,
        zig,
        zig_triple,
        "alsa",
        ALSA_SYM,
        "libasound.so.2",
        "libasound.so",
    )?;
    build_stub(
        &root,
        &lib_dir,
        zig,
        zig_triple,
        "udev",
        UDEV_SYM,
        "libudev.so.1",
        "libudev.so",
    )?;

    write_pc(
        &pkgconfig_dir.join("alsa.pc"),
        &prefix,
        "alsa",
        "1.2.8",
        "-lasound",
    )?;
    write_pc(
        &pkgconfig_dir.join("libudev.pc"),
        &prefix,
        "libudev",
        "252",
        "-ludev",
    )?;
    fs::write(&stamp_path, stamp)
        .with_context(|| format!("writing sysroot stamp {}", stamp_path.display()))?;

    Ok(Sysroot {
        root,
        lib_dir,
        pkgconfig_dir,
    })
}

#[allow(clippy::too_many_arguments)]
fn build_stub(
    root: &Path,
    lib_dir: &Path,
    zig: &Path,
    zig_triple: &str,
    stem: &str,
    table: &str,
    soname: &str,
    plain_so: &str,
) -> Result<()> {
    let c_path = root.join(format!("{stem}.c"));
    let map_path = root.join(format!("{stem}.map"));
    let versioned_path = lib_dir.join(soname);
    let plain_path = lib_dir.join(plain_so);

    fs::write(&c_path, render_stub_c(table)?)
        .with_context(|| format!("writing {}", c_path.display()))?;
    fs::write(&map_path, render_version_script(table)?)
        .with_context(|| format!("writing {}", map_path.display()))?;

    let mut version_script_arg = std::ffi::OsString::from("-Wl,--version-script=");
    version_script_arg.push(&map_path);

    let output = Command::new(zig)
        .arg("cc")
        .arg("-target")
        .arg(zig_triple)
        .arg("-shared")
        .arg(format!("-Wl,--soname={soname}"))
        .arg(version_script_arg)
        .arg("-o")
        .arg(&versioned_path)
        .arg(&c_path)
        .output()
        .with_context(|| format!("running {} cc to build {soname}", zig.display()))?;
    ensure!(
        output.status.success(),
        "zig cc failed building {soname} ({}): {}",
        output.status,
        String::from_utf8_lossy(&output.stderr).trim()
    );
    // Copy rather than symlink so Windows hosts need no symlink privileges.
    fs::copy(&versioned_path, &plain_path).with_context(|| {
        format!(
            "copying {} to {}",
            versioned_path.display(),
            plain_path.display()
        )
    })?;
    Ok(())
}

fn write_pc(dest: &Path, prefix: &str, name: &str, version: &str, lib_flag: &str) -> Result<()> {
    let text = format!(
        "prefix={prefix}\n\
         exec_prefix=${{prefix}}\n\
         libdir=${{exec_prefix}}/lib\n\
         \n\
         Name: {name}\n\
         Description: Synthesized {name} link stub for Linterna Linux cross-compilation\n\
         Version: {version}\n\
         Libs: -L${{libdir}} {lib_flag}\n"
    );
    fs::write(dest, text).with_context(|| format!("writing {}", dest.display()))
}

fn pc_prefix(root: &Path) -> String {
    let canonical = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let text = canonical.to_string_lossy();
    let stripped = text.strip_prefix(r"\\?\").unwrap_or(&text);
    stripped.replace('\\', "/").replace(' ', r"\ ")
}

fn zig_target(target: &str) -> Result<&'static str> {
    match target {
        "x86_64-unknown-linux-gnu" => Ok("x86_64-linux-gnu"),
        "aarch64-unknown-linux-gnu" => Ok("aarch64-linux-gnu"),
        _ => bail!("unsupported Linux target for synthesized sysroot: {target}"),
    }
}

fn parse_table(table: &str) -> Result<Vec<(String, Vec<String>)>> {
    let mut groups: Vec<(String, Vec<String>)> = Vec::new();
    let mut seen_symbols = BTreeSet::new();
    for (idx, raw) in table.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.split_whitespace().collect();
        ensure!(
            parts.len() == 2,
            "symbol table line {}: expected `<version> <symbol>`, found {line:?}",
            idx + 1
        );
        let (version, symbol) = (parts[0], parts[1]);
        ensure!(
            valid_version(version),
            "symbol table line {}: invalid ELF version {version:?}",
            idx + 1
        );
        ensure!(
            valid_ident(symbol),
            "symbol table line {}: invalid C symbol {symbol:?}",
            idx + 1
        );
        ensure!(
            seen_symbols.insert(symbol.to_string()),
            "symbol table line {}: duplicate symbol {symbol:?}",
            idx + 1
        );
        if let Some((_, list)) = groups.iter_mut().find(|(v, _)| v == version) {
            list.push(symbol.to_string());
        } else {
            groups.push((version.to_string(), vec![symbol.to_string()]));
        }
    }
    ensure!(!groups.is_empty(), "symbol table has no symbols");
    Ok(groups)
}

fn valid_ident(s: &str) -> bool {
    let mut chars = s.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn valid_version(s: &str) -> bool {
    let mut chars = s.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.')
}

fn compute_stamp(target: &str, prefix: &str) -> String {
    let mut h1: u64 = 0xcbf2_9ce4_8422_2325;
    let mut h2: u64 = 0x8422_2325_cbf2_9ce4;
    for chunk in [
        b"linterna-sysroot-v1\0".as_slice(),
        target.as_bytes(),
        b"\0",
        prefix.as_bytes(),
        b"\0",
        ALSA_SYM.as_bytes(),
        b"\0",
        UDEV_SYM.as_bytes(),
    ] {
        for &b in chunk {
            h1 ^= u64::from(b);
            h1 = h1.wrapping_mul(0x0000_0100_0000_01b3);
            h2 = h2.wrapping_mul(0x0000_0100_0000_01b3);
            h2 ^= u64::from(b);
        }
    }
    format!("{h1:016x}{h2:016x}\n")
}
