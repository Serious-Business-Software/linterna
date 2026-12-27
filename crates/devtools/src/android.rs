//! Package and run a Linterna game crate for Android and Google Play (`cargo xtask android`).
//!
//! Generates and builds a self-contained Gradle + `GameActivity` project under `android/<Name>/` (or
//! `dist/android/<Name>/project/` for ad-hoc builds) producing debug/release APKs and signed Google Play App
//! Bundles (`.aab`) with 16 KB ELF page alignment.

use crate::ios::{cargo_metadata, display_name, package_entry};
use anyhow::{Context, Result, bail};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Target Android ABIs supported by Linterna.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, clap::ValueEnum)]
pub enum AndroidAbi {
    #[default]
    #[value(name = "arm64-v8a")]
    Arm64V8a,
    #[value(name = "x86_64")]
    X86_64,
    #[value(name = "armeabi-v7a")]
    ArmeabiV7a,
}

impl AndroidAbi {
    /// Android ABI folder name under `jniLibs/`.
    pub fn abi_name(self) -> &'static str {
        match self {
            Self::Arm64V8a => "arm64-v8a",
            Self::X86_64 => "x86_64",
            Self::ArmeabiV7a => "armeabi-v7a",
        }
    }

    /// Rust target triple for this ABI.
    pub fn rust_triple(self) -> &'static str {
        match self {
            Self::Arm64V8a => "aarch64-linux-android",
            Self::X86_64 => "x86_64-linux-android",
            Self::ArmeabiV7a => "armv7-linux-androideabi",
        }
    }
}

/// Version metadata for Google Play (`versionName` and monotonic `versionCode`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AndroidVersion {
    pub name: String,
    pub code: u32,
}

impl AndroidVersion {
    /// Reads `versionName` (Cargo package `version`) and `versionCode` (`[package.metadata.linterna]
    /// android_version_code`, defaulting to `1`) from `cargo metadata --no-deps --format-version 1`.
    pub fn from_metadata(metadata: &serde_json::Value, package: &str) -> Result<AndroidVersion> {
        let entry = package_entry(metadata, package)?;
        let name = entry["version"]
            .as_str()
            .with_context(|| format!("{package} has no version in cargo metadata"))?
            .to_string();
        let code = match &entry["metadata"]["linterna"]["android_version_code"] {
            serde_json::Value::Null => 1,
            serde_json::Value::Number(n) => match n.as_u64() {
                Some(v) if (1..=u64::from(u32::MAX)).contains(&v) => v as u32,
                _ => bail!(
                    "{package}: package.metadata.linterna.android_version_code must be an integer >= 1, not {n}"
                ),
            },
            other => bail!(
                "{package}: package.metadata.linterna.android_version_code must be an integer >= 1, not {other}"
            ),
        };
        Ok(AndroidVersion { name, code })
    }

    /// Reads the version of `package` in the workspace at `root`.
    pub fn of_package(root: &Path, package: &str) -> Result<AndroidVersion> {
        AndroidVersion::from_metadata(&cargo_metadata(root)?, package)
    }
}

/// Validates a dotted Java/Android application ID (at least two segments, each starting with a letter).
pub fn validate_application_id(id: &str) -> Result<()> {
    let segments: Vec<&str> = id.split('.').collect();
    if segments.len() < 2 {
        bail!("android_application_id {id:?} must have at least two dot-separated segments");
    }
    for seg in segments {
        let mut chars = seg.chars();
        let first_ok = chars.next().is_some_and(|c| c.is_ascii_alphabetic());
        if !first_ok || !chars.all(|c| c.is_ascii_alphanumeric() || c == '_') {
            bail!(
                "android_application_id {id:?} has invalid segment {seg:?} (use ASCII letters, digits, or _)"
            );
        }
    }
    Ok(())
}

/// Default Android `applicationId` for `package`: `coin_rush` becomes `dev.seriousbusiness.coin_rush`.
pub fn android_application_id(package: &str) -> String {
    let mut segment: String = package
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    if !segment
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic())
    {
        segment.insert_str(0, "app_");
    }
    format!("dev.seriousbusiness.{segment}")
}

/// Reads `android_application_id` from `[package.metadata.linterna]` if set, otherwise computes the default.
pub fn application_id_from_metadata(metadata: &serde_json::Value, package: &str) -> Result<String> {
    let entry = package_entry(metadata, package)?;
    match &entry["metadata"]["linterna"]["android_application_id"] {
        serde_json::Value::Null => Ok(android_application_id(package)),
        serde_json::Value::String(id) => {
            validate_application_id(id)?;
            Ok(id.clone())
        }
        other => bail!(
            "{package}: package.metadata.linterna.android_application_id must be a string, not {other}"
        ),
    }
}

/// Increments `android_version_code` under `[package.metadata.linterna]` in `package`'s `Cargo.toml` by 1 and
/// verifies the result with `cargo metadata`.
pub fn bump_version_code(root: &Path, package: &str) -> Result<u32> {
    let metadata = cargo_metadata(root)?;
    let next = AndroidVersion::from_metadata(&metadata, package)?
        .code
        .checked_add(1)
        .context("android_version_code overflow")?;
    let path = package_entry(&metadata, package)?["manifest_path"]
        .as_str()
        .map(PathBuf::from)
        .with_context(|| format!("cargo did not say where {package}'s manifest is"))?;
    let before =
        fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
    let line = format!("android_version_code = {next}");
    let mut lines: Vec<String> = before.lines().map(str::to_string).collect();
    let header = lines
        .iter()
        .position(|l| l.trim() == "[package.metadata.linterna]");
    match header {
        Some(at) => {
            let end = (at + 1..lines.len())
                .find(|&i| lines[i].trim_start().starts_with('['))
                .unwrap_or(lines.len());
            let key = (at + 1..end).find(|&i| {
                let rest = lines[i].trim_start().strip_prefix("android_version_code");
                rest.is_some_and(|r| r.trim_start().starts_with('='))
            });
            match key {
                Some(i) => lines[i] = line,
                None => lines.insert(at + 1, line),
            }
        }
        None => lines.extend([String::new(), "[package.metadata.linterna]".into(), line]),
    }
    fs::write(&path, lines.join("\n") + "\n")?;
    match AndroidVersion::of_package(root, package) {
        Ok(read) if read.code == next => Ok(next),
        _ => {
            fs::write(&path, &before)?;
            bail!(
                "could not set android_version_code = {next} in {}; set it under [package.metadata.linterna]",
                path.display()
            )
        }
    }
}

/// Locates the installed Android SDK (`ANDROID_HOME`, `ANDROID_SDK_ROOT`, or `~/Library/Android/sdk` /
/// `~/Android/Sdk`).
pub fn find_android_sdk() -> Option<PathBuf> {
    for key in ["ANDROID_HOME", "ANDROID_SDK_ROOT"] {
        if let Some(val) = std::env::var_os(key).filter(|v| !v.is_empty()) {
            let p = PathBuf::from(val);
            if p.is_dir() {
                return Some(p);
            }
        }
    }
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        for rel in ["Library/Android/sdk", "Android/Sdk"] {
            let p = home.join(rel);
            if p.is_dir() {
                return Some(p);
            }
        }
    }
    None
}

/// Locates a suitable JDK home (Java 17+) for Gradle and AGP.
pub fn find_java_home() -> Option<PathBuf> {
    if let Some(val) = std::env::var_os("JAVA_HOME").filter(|v| !v.is_empty()) {
        let p = PathBuf::from(val);
        if p.join("bin/java").is_file() {
            return Some(p);
        }
    }
    let candidates = [
        PathBuf::from("/opt/homebrew/opt/openjdk@21/libexec/openjdk.jdk/Contents/Home"),
        PathBuf::from("/opt/homebrew/opt/openjdk@17/libexec/openjdk.jdk/Contents/Home"),
    ];
    for c in candidates {
        if c.join("bin/java").is_file() {
            return Some(c);
        }
    }
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        let jvm_dir = home.join("Library/Java/JavaVirtualMachines");
        if let Ok(entries) = fs::read_dir(&jvm_dir) {
            let mut dirs: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path().join("Contents/Home"))
                .filter(|p| p.join("bin/java").is_file())
                .collect();
            dirs.sort();
            if let Some(found) = dirs.pop() {
                return Some(found);
            }
        }
    }
    None
}

/// Locates `gradle` (a project's `gradlew`, `gradle` on `PATH`, or a cached Gradle wrapper dist in `~/.gradle`).
pub fn find_gradle(project_dir: &Path) -> Result<PathBuf> {
    let gradlew = project_dir.join("gradlew");
    if gradlew.is_file() {
        return Ok(gradlew);
    }
    if let Some(path) = which("gradle") {
        return Ok(path);
    }
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        let dists = home.join(".gradle/wrapper/dists");
        let mut found = Vec::new();
        if let Ok(entries) = fs::read_dir(&dists) {
            for dist in entries.flatten() {
                let name = dist.file_name();
                let name = name.to_string_lossy();
                if !name.starts_with("gradle-9.") && !name.starts_with("gradle-8.") {
                    continue;
                }
                if let Ok(hashes) = fs::read_dir(dist.path()) {
                    for hash_dir in hashes.flatten() {
                        if let Ok(inner) = fs::read_dir(hash_dir.path()) {
                            for sub in inner.flatten() {
                                let bin = sub.path().join("bin/gradle");
                                if bin.is_file() {
                                    found.push(bin);
                                }
                            }
                        }
                    }
                }
            }
        }
        found.sort();
        // Prefer 9.4.1 when cached (matches AGP 9.2.0), else latest found.
        if let Some(exact) = found
            .iter()
            .find(|p| p.to_string_lossy().contains("gradle-9.4.1"))
        {
            return Ok(exact.clone());
        }
        if let Some(last) = found.pop() {
            return Ok(last);
        }
    }
    bail!("could not find `gradlew` or `gradle`; install Gradle or add it to PATH")
}

/// Locates `adb` on `PATH`, `~/.local/bin/adb`, or inside the Android SDK's `platform-tools/`.
pub fn find_adb(sdk: Option<&Path>) -> Result<PathBuf> {
    if let Some(p) = which("adb") {
        return Ok(p);
    }
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        let local = home.join(".local/bin/adb");
        if local.is_file() {
            return Ok(local);
        }
    }
    if let Some(sdk) = sdk {
        let p = sdk.join("platform-tools/adb");
        if p.is_file() {
            return Ok(p);
        }
    }
    bail!("could not find `adb`; install Android platform-tools or add adb to PATH")
}

fn which(program: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(program);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

/// Output directory under `dist/android/<Name>/` for built APKs and AABs.
pub fn dist_dir(root: &Path, package: &str) -> PathBuf {
    root.join("dist/android")
        .join(display_name(package).replace(' ', ""))
}

/// Build options for [`build`].
pub struct BuildOptions<'a> {
    pub release: bool,
    pub aab: bool,
    pub abi: Option<AndroidAbi>,
    pub run: Option<Option<&'a str>>,
    pub out: Option<&'a Path>,
}

/// Builds `package` as an Android APK or Google Play App Bundle (`.aab`), copies the output to
/// `dist/android/<Name>/`, and optionally installs/launches an APK on a connected Android device or emulator.
pub fn build(root: &Path, package: &str, opts: &BuildOptions<'_>) -> Result<PathBuf> {
    build_with_model_stage(root, package, opts, None)
}

/// Builds `package` as an Android APK or `.aab`, optionally passing a staged `L3D2` model folder
/// and `cfg(linterna_model_stage)` flags through Gradle to `build-rust.sh`.
pub fn build_with_model_stage(
    root: &Path,
    package: &str,
    opts: &BuildOptions<'_>,
    model_stage: Option<&Path>,
) -> Result<PathBuf> {
    if opts.aab && opts.run.is_some() {
        bail!("--run installs APKs only; omit --aab when launching on a device");
    }
    let sdk = find_android_sdk().context(
        "Android SDK not found; set ANDROID_HOME or install Android SDK in ~/Library/Android/sdk",
    )?;
    let java_home = find_java_home();

    let project_name = display_name(package).replace(' ', "");
    let committed_dir = root.join("android").join(&project_name);
    let project_dir = match opts.out {
        Some(out) if out.is_absolute() => out.to_path_buf(),
        Some(out) => root.join(out),
        None if committed_dir.join("app/build.gradle.kts").is_file() => committed_dir,
        None => root
            .join("dist/android")
            .join(&project_name)
            .join("project"),
    };
    crate::android_gradle::write_project(root, package, Some(&project_dir))?;

    let abis = match opts.abi {
        Some(abi) => abi.abi_name().to_string(),
        None if opts.release => "arm64-v8a".to_string(),
        None => detect_target_abi(&sdk, opts.run.as_ref().and_then(|s| *s)),
    };

    let task = match (opts.release, opts.aab) {
        (true, true) => "bundleRelease",
        (true, false) => "assembleRelease",
        (false, true) => "bundleDebug",
        (false, false) => "assembleDebug",
    };

    let gradle = find_gradle(&project_dir)?;
    let mut cmd = Command::new(&gradle);
    cmd.current_dir(&project_dir)
        .arg(task)
        .arg(format!("-PlinternaAbis={abis}"))
        .arg("--console=plain")
        .env("ANDROID_HOME", &sdk)
        .env("ANDROID_SDK_ROOT", &sdk)
        .stdin(Stdio::null());
    if let Some(java) = &java_home {
        cmd.env("JAVA_HOME", java);
    }
    if let Some(stage_dir) = model_stage {
        let existing = std::env::var("LINTERNA_RUSTFLAGS").ok();
        cmd.env(crate::models3d_pack::MODEL_STAGE_ENV, stage_dir)
            .env(
                "LINTERNA_RUSTFLAGS",
                crate::models3d_pack::model_stage_rustflags(existing.as_deref()),
            );
    }
    let status = cmd
        .status()
        .with_context(|| format!("could not start Gradle ({})", gradle.display()))?;
    if !status.success() {
        bail!("Gradle task {task} failed ({status})");
    }

    let artifact = find_gradle_artifact(&project_dir, opts.release, opts.aab)?;
    let out_dir = dist_dir(root, package);
    fs::create_dir_all(&out_dir)?;
    let file_name = artifact
        .file_name()
        .context("Gradle output has no file name")?;
    let dest = out_dir.join(file_name);
    fs::copy(&artifact, &dest)
        .with_context(|| format!("copying {} to {}", artifact.display(), dest.display()))?;
    println!("wrote {}", dest.display());

    if let Some(serial_opt) = opts.run {
        let adb = find_adb(Some(&sdk))?;
        let app_id = application_id_from_metadata(&cargo_metadata(root)?, package)?;
        let dest_str = dest.to_string_lossy().into_owned();
        let mut install_args: Vec<&str> = Vec::new();
        if let Some(serial) = serial_opt {
            install_args.extend(["-s", serial]);
        }
        install_args.extend(["install", "-r", &dest_str]);
        run_tool(&adb, &install_args)?;

        let component = format!("{app_id}/.MainActivity");
        let mut start_args: Vec<&str> = Vec::new();
        if let Some(serial) = serial_opt {
            start_args.extend(["-s", serial]);
        }
        start_args.extend(["shell", "am", "start", "-W", "-n", &component]);
        run_tool(&adb, &start_args)?;
    }
    Ok(dest)
}

fn detect_target_abi(sdk: &Path, serial: Option<&str>) -> String {
    if let Ok(adb) = find_adb(Some(sdk)) {
        let mut args = Vec::new();
        if let Some(s) = serial {
            args.extend(["-s", s]);
        }
        args.extend(["shell", "getprop", "ro.product.cpu.abi"]);
        if let Ok(out) = Command::new(&adb).args(&args).output()
            && out.status.success()
        {
            let abi = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if matches!(abi.as_str(), "arm64-v8a" | "x86_64" | "armeabi-v7a") {
                return abi;
            }
        }
    }
    "arm64-v8a".to_string()
}

fn find_gradle_artifact(project_dir: &Path, release: bool, aab: bool) -> Result<PathBuf> {
    let kind = if release { "release" } else { "debug" };
    let (dir, ext) = if aab {
        (
            project_dir.join("app/build/outputs/bundle").join(kind),
            "aab",
        )
    } else {
        (project_dir.join("app/build/outputs/apk").join(kind), "apk")
    };
    let entries = fs::read_dir(&dir)
        .with_context(|| format!("reading Gradle output directory {}", dir.display()))?;
    let mut matches: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some(ext))
        .collect();
    matches.sort();
    matches
        .into_iter()
        .next()
        .with_context(|| format!("no .{ext} found in {}", dir.display()))
}

fn run_tool(program: &Path, args: &[&str]) -> Result<()> {
    let status = Command::new(program)
        .args(args)
        .status()
        .with_context(|| format!("could not start {}", program.display()))?;
    if !status.success() {
        bail!("{} {} failed ({status})", program.display(), args.join(" "));
    }
    Ok(())
}
