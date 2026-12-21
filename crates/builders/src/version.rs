//! One version and one build number for every platform. The version is the package's own `version`; the build number is
//! kept in the keys the iOS and Android projects already read, `ios_build` and `android_version_code`, which a bump
//! always sets to the same number.

use crate::{GameInfo, Release};
use anyhow::{Context, Result, bail, ensure};
use std::path::Path;
use std::str::FromStr;

const KEYS: [&str; 2] = ["ios_build", "android_version_code"];
const TABLE: &str = "[package.metadata.linterna]";

/// How a release moves the version. Every bump also raises the build number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Bump {
    /// Only the build number: the same version uploaded again.
    Build,
    Patch,
    Minor,
    Major,
    /// This version, which may not be older than the current one.
    To([u64; 3]),
}

impl FromStr for Bump {
    type Err = anyhow::Error;

    fn from_str(text: &str) -> Result<Bump> {
        Ok(match text {
            "build" => Bump::Build,
            "patch" => Bump::Patch,
            "minor" => Bump::Minor,
            "major" => Bump::Major,
            _ => Bump::To(numbers(text).with_context(|| {
                format!("{text:?} is not build, patch, minor, major or a version such as 1.2.0")
            })?),
        })
    }
}

/// The three numbers of `1.2.0`. The App Store takes nothing more, such as `-beta`.
fn numbers(version: &str) -> Option<[u64; 3]> {
    let parts: Vec<u64> = version.split('.').filter_map(|p| p.parse().ok()).collect();
    let numbers: [u64; 3] = parts.try_into().ok()?;
    (join(numbers) == version).then_some(numbers)
}

fn join([major, minor, patch]: [u64; 3]) -> String {
    format!("{major}.{minor}.{patch}")
}

impl GameInfo {
    fn numbers(&self) -> Result<[u64; 3]> {
        numbers(&self.version).with_context(|| {
            format!(
                "{} is at version {}, but the stores take three numbers such as 1.2.0",
                self.package, self.version
            )
        })
    }

    /// Both stores' build numbers, 1 when unset.
    fn builds(&self) -> Result<[u32; 2]> {
        let read = |key: &str| match self.setting(key) {
            None => Ok(1),
            Some(value) => value
                .as_u64()
                .and_then(|n| u32::try_from(n).ok())
                .filter(|n| *n >= 1)
                .with_context(|| {
                    format!("{key} in {} must be a whole number from 1", self.package)
                }),
        };
        Ok([read(KEYS[0])?, read(KEYS[1])?])
    }

    /// The release at the version and build number the manifest has now.
    pub fn release(&self, signed: bool) -> Result<Release> {
        let version = join(self.numbers()?);
        let [ios, android] = self.builds()?;
        ensure!(
            ios == android,
            "{} is at build {ios} on iOS and {android} on Android; release with `--bump build` to give every platform \
             the next one",
            self.package
        );
        Ok(Release {
            version,
            build: ios,
            signed,
        })
    }

    /// The release `bump` leads to, without changing the manifest.
    pub fn next(&self, bump: &Bump, signed: bool) -> Result<Release> {
        let now = self.numbers()?;
        let [major, minor, patch] = now;
        let version = match *bump {
            Bump::Build => now,
            Bump::Patch => [major, minor, patch + 1],
            Bump::Minor => [major, minor + 1, 0],
            Bump::Major => [major + 1, 0, 0],
            Bump::To(version) => version,
        };
        ensure!(
            version >= now,
            "{} is older than {}",
            join(version),
            join(now)
        );
        let [ios, android] = self.builds()?;
        Ok(Release {
            version: join(version),
            build: ios
                .max(android)
                .checked_add(1)
                .context("no higher build number")?,
            signed,
        })
    }

    /// Writes the release `bump` leads to into the game's manifest and its entry in `Cargo.lock`, and reads it back.
    /// Both files are put back as they were if cargo does not agree.
    pub fn bump(&self, bump: &Bump, signed: bool) -> Result<Release> {
        let next = self.next(bump, signed)?;
        let manifest = self.dir.join("Cargo.toml");
        let lock = self.root.join("Cargo.lock");
        let read = |path: &Path| {
            std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))
        };
        let before = read(&manifest)?;
        let lock_before = lock.is_file().then(|| read(&lock)).transpose()?;
        std::fs::write(&manifest, edit_manifest(&before, &next))?;
        if let Some(text) = &lock_before {
            std::fs::write(&lock, edit_lock(text, &self.package, &next.version))?;
        }
        let found = GameInfo::load(&self.root, &self.package).and_then(|g| g.release(signed));
        if found.as_ref().is_ok_and(|r| *r == next) {
            return Ok(next);
        }
        std::fs::write(&manifest, &before)?;
        if let Some(text) = &lock_before {
            std::fs::write(&lock, text)?;
        }
        bail!(
            "could not set version {} and build {} in {}; set `version`, `ios_build` and `android_version_code` by hand",
            next.version,
            next.build,
            manifest.display()
        )
    }
}

/// The key a manifest line sets, `version` for `version.workspace = true` too.
fn key_of(line: &str) -> &str {
    let key = line.split_once('=').map_or("", |(key, _)| key);
    key.split('.').next().unwrap_or("").trim()
}

/// `text` with the release's version under `[package]` and both build keys under [`TABLE`], which is added at the end
/// when missing. Every other line stays as it is.
fn edit_manifest(text: &str, next: &Release) -> String {
    let mut lines: Vec<String> = text.lines().map(String::from).collect();
    if !lines.iter().any(|l| l.trim() == TABLE) {
        lines.extend([String::new(), TABLE.into()]);
    }
    let (version, build) = (format!("{:?}", next.version), next.build.to_string());
    set(&mut lines, "[package]", None, "version", &version);
    set(&mut lines, TABLE, None, KEYS[0], &build);
    set(&mut lines, TABLE, Some(KEYS[0]), KEYS[1], &build);
    lines.join("\n") + "\n"
}

/// Sets `key` in the table under `header`. A new key goes under the line that sets `after`, or first in the table.
fn set(lines: &mut Vec<String>, header: &str, after: Option<&str>, key: &str, value: &str) {
    let Some(at) = lines.iter().position(|l| l.trim() == header) else {
        return;
    };
    let end = (at + 1..lines.len())
        .find(|&i| lines[i].trim_start().starts_with('['))
        .unwrap_or(lines.len());
    let find = |key: &str| (at + 1..end).find(|&i| key_of(&lines[i]) == key);
    let line = format!("{key} = {value}");
    match find(key) {
        Some(i) => lines[i] = line,
        None => lines.insert(after.and_then(find).unwrap_or(at) + 1, line),
    }
}

/// `text` with `version` in the entry of the workspace's own `package`, which has no `source` line.
fn edit_lock(text: &str, package: &str, version: &str) -> String {
    let name = format!("name = {package:?}");
    let entries = text.split("[[package]]").map(|entry| {
        let own = entry.lines().any(|l| l == name) && !entry.contains("\nsource = ");
        let old = entry.lines().find(|l| l.starts_with("version = "));
        match old {
            Some(old) if own => entry.replacen(old, &format!("version = {version:?}"), 1),
            _ => entry.to_string(),
        }
    });
    entries.collect::<Vec<_>>().join("[[package]]")
}
