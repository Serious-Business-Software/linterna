//! One release: every chosen builder at one version, all or nothing, into one folder with a record of what is in it.

use crate::{Artifact, Builder, Builders, Bump, GameInfo, Release, Signing};
use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

/// `cargo xtask release <game>`: what to release, for a game repository's own command line to embed.
#[derive(Clone, Debug, clap::Args)]
pub struct ReleaseArgs {
    /// The game's package.
    pub game: String,
    /// Only these platforms, separated by commas (default: every platform this repository has a builder for,
    /// except one that only some games can run on, such as `playdate`).
    #[arg(long, value_delimiter = ',')]
    pub platform: Vec<String>,
    /// Move the version first: `build`, `patch`, `minor`, `major` or a version such as 1.2.0. Every one also raises
    /// the build number, on every platform together.
    #[arg(long)]
    pub bump: Option<Bump>,
    /// Build without signing, to try the whole release. The files cannot go to a store.
    #[arg(long)]
    pub unsigned: bool,
    /// Only say what this machine lacks; change and build nothing.
    #[arg(long)]
    pub check: bool,
}

impl Builders {
    /// Releases a game of the repository at `root` and returns the folder with its files,
    /// `dist/release/<Name>/<version>-<build>/` (`-unsigned` added without signing), or `None` for a check.
    pub fn release(&self, root: &Path, args: &ReleaseArgs) -> Result<Option<PathBuf>> {
        let builders = self.choose(&args.platform)?;
        // Builders run tools in other folders, so every path they get is absolute.
        let root = &std::path::absolute(root)?;
        let game = GameInfo::load(root, &args.game)?;
        let signed = !args.unsigned;
        let release = match &args.bump {
            Some(bump) => game.next(bump, signed)?,
            None => game.release(signed)?,
        };
        let label = format!("{} {}+{}", game.package, release.version, release.build);
        let parent = root.join("dist/release").join(game.name());
        let suffix = if signed { "" } else { "-unsigned" };
        let folder = format!("{}-{}{suffix}", release.version, release.build);
        let done = parent.join(&folder);
        ensure!(
            args.check || !signed || !done.exists(),
            "{label} was already released into {}; use `--bump build` for another build of the same version",
            done.display()
        );
        check_needs(&builders, &game, &release)?;
        if args.check {
            println!("{label} is ready to build for {}", names(&builders));
            return Ok(None);
        }
        make_lock(root)?;
        let game = match &args.bump {
            Some(bump) => {
                game.bump(bump, signed)?;
                GameInfo::load(root, &args.game)?
            }
            None => game,
        };
        let staging = Staging(parent.join(format!(".staging-{}", std::process::id())));
        let built = build_all(&builders, &game, &release, &staging.0);
        let artifacts = match args.bump {
            Some(_) => built.with_context(|| {
                format!("{label} was not released; its manifest is already at {}, so run again without --bump", release.version)
            })?,
            None => built?,
        };
        let record = json!({
            "game": game.package,
            "version": release.version,
            "build": release.build,
            "commit": git(root, &["rev-parse", "HEAD"]),
            "uncommitted_changes": git(root, &["status", "--porcelain"]).map(|s| !s.is_empty()),
            "artifacts": artifacts,
        });
        let text = serde_json::to_string_pretty(&record)? + "\n";
        fs::write(staging.0.join("release.json"), text)?;
        if done.exists() {
            fs::remove_dir_all(&done).with_context(|| format!("replacing {}", done.display()))?;
        }
        fs::rename(&staging.0, &done).with_context(|| format!("writing {}", done.display()))?;
        println!(
            "released {label} for {} in {}",
            names(&builders),
            done.display()
        );
        Ok(Some(done))
    }
}

/// Resolves the repository's `Cargo.lock` if it has none, as before its first build: every platform is built from the
/// same locked versions, and Xcode's Run Scripts refuse to build without them.
fn make_lock(root: &Path) -> Result<()> {
    if root.join("Cargo.lock").is_file() {
        return Ok(());
    }
    let status = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
        .current_dir(root)
        .arg("generate-lockfile")
        .status()
        .context("could not start cargo")?;
    ensure!(
        status.success(),
        "cargo could not make a Cargo.lock in {}",
        root.display()
    );
    Ok(())
}

/// The folder a release is built in, removed unless it was renamed into place.
struct Staging(PathBuf);

impl Drop for Staging {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn names(builders: &[&dyn Builder]) -> String {
    let names: Vec<&str> = builders.iter().map(|b| b.platform()).collect();
    names.join(", ")
}

/// Asks every builder what is missing, and fails with all of it.
fn check_needs(builders: &[&dyn Builder], game: &GameInfo, release: &Release) -> Result<()> {
    let mut missing = String::new();
    for builder in builders {
        for need in builder.needs(game, release) {
            let platform = builder.platform();
            missing.push_str(&format!("\n  {platform}: {}. {}", need.what, need.fix));
        }
    }
    ensure!(
        missing.is_empty(),
        "{} cannot be released from this machine yet. Missing:{missing}\nUse `--platform` to release fewer platforms.",
        game.package
    );
    Ok(())
}

/// Prepares every platform, then builds each into its own folder under `staging`. Returns their records.
fn build_all(
    builders: &[&dyn Builder],
    game: &GameInfo,
    release: &Release,
    staging: &Path,
) -> Result<Vec<Value>> {
    for builder in builders {
        let failed = || format!("preparing {} for {}", game.package, builder.platform());
        builder.prepare(game, release).with_context(failed)?;
    }
    let mut records = Vec::new();
    for builder in builders {
        let platform = builder.platform();
        println!("building {} for {platform}", game.package);
        let out = staging.join(platform);
        fs::create_dir_all(&out)?;
        let failed = || format!("building {} for {platform}", game.package);
        let made = builder.build(game, release, &out).with_context(failed)?;
        ensure!(!made.is_empty(), "the {platform} builder made nothing");
        for artifact in made {
            records.push(record(platform, &artifact, release, &out)?);
        }
    }
    Ok(records)
}

/// The record of one artifact, once it is known to be there and signed as the release asks.
fn record(platform: &str, artifact: &Artifact, release: &Release, out: &Path) -> Result<Value> {
    let path = &artifact.path;
    let inside = path.components().all(|c| matches!(c, Component::Normal(_)));
    ensure!(
        inside && out.join(path).exists(),
        "the {platform} builder reported {}, which is not in its folder",
        path.display()
    );
    let signing = match artifact.signing {
        Signing::NotNeeded => "not needed",
        Signing::Signed => "signed",
        Signing::Unsigned if release.signed => bail!(
            "the {platform} builder left {} unsigned; use `--unsigned` to allow that",
            path.display()
        ),
        Signing::Unsigned => "unsigned",
    };
    let path = Path::new(platform).join(path);
    Ok(json!({
        "platform": platform,
        "path": path.to_string_lossy().replace('\\', "/"),
        "kind": artifact.kind,
        "signing": signing,
    }))
}

/// What a git command prints in `root`, or `None` outside a git repository.
fn git(root: &Path, args: &[&str]) -> Option<String> {
    let output = Command::new("git").current_dir(root).args(args).output();
    let output = output.ok().filter(|o| o.status.success())?;
    Some(String::from_utf8_lossy(&output.stdout).trim().to_string())
}
