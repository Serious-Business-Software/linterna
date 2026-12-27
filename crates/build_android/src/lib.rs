//! The Android builder: a game as an App Bundle (`.aab`) for Google Play, through the Gradle project that
//! `cargo xtask android <game> --gradle` writes into `android/<Name>/`.
//!
//! The upload key's place and passwords stay in `android/<Name>/signing.properties`, which git ignores and only Gradle
//! reads. The Play Billing dependency and its permission, when a game sells anything, belong in that project's
//! generator (`devtools::android_gradle`).
#![forbid(unsafe_code)]

use anyhow::{Context, Result, ensure};
use builders::{Artifact, Builder, GameInfo, Need, Release, Signing, tools};
use devtools::android::{self, AndroidAbi, BuildOptions};
use devtools::model_stage::{ModelStage, process_env};
use devtools::models3d_pack::L3d2Profile;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Builds a game for Google Play.
#[derive(Clone, Copy, Debug, Default)]
pub struct Android;

fn project(game: &GameInfo) -> PathBuf {
    game.root.join("android").join(game.name())
}

/// Whether Gradle will sign the bundle: the project signs whenever this file is there.
fn has_signing(game: &GameInfo) -> bool {
    project(game).join("signing.properties").is_file()
}

/// Whether the project's `build-rust.sh` will find an NDK.
fn has_ndk(sdk: &Path) -> bool {
    let set = std::env::var_os("ANDROID_NDK_HOME").is_some_and(|p| Path::new(&p).is_dir());
    let side_by_side = fs::read_dir(sdk.join("ndk")).is_ok_and(|mut d| d.next().is_some());
    set || side_by_side || sdk.join("ndk-bundle").is_dir()
}

/// The major version of the Java that Gradle will run on, or `None` if none runs: a Mac without Java still has a `java`,
/// which only says so and fails.
fn java_version() -> Option<u32> {
    let java = android::find_java_home().map_or("java".into(), |home| home.join("bin/java"));
    let output = Command::new(java).arg("-version").output().ok()?;
    let text = String::from_utf8_lossy(&output.stderr);
    let quoted = text.split("version \"").nth(1)?;
    let major = quoted.split(|c: char| !c.is_ascii_digit()).next()?;
    let runs = output.status.success();
    runs.then(|| major.parse().ok()).flatten()
}

/// Gives the project the game's own locked versions, plus what only its wrapper needs. The project keeps a lock that it
/// already has, and builds offline with it, so without this every later release would use the first one's versions.
fn follow_lock(game: &GameInfo) -> Result<()> {
    let lock = game.root.join("Cargo.lock");
    if !lock.is_file() {
        return Ok(());
    }
    let rust = project(game).join("rust");
    fs::copy(&lock, rust.join("Cargo.lock"))
        .with_context(|| format!("copying {} to {}", lock.display(), rust.display()))?;
    let status = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
        .current_dir(&rust)
        .args(["metadata", "--format-version", "1"])
        .stdout(Stdio::null())
        .status()
        .context("could not start cargo")?;
    ensure!(
        status.success(),
        "cargo could not resolve {}",
        rust.display()
    );
    Ok(())
}

impl Builder for Android {
    fn platform(&self) -> &str {
        "android"
    }

    fn needs(&self, game: &GameInfo, release: &Release) -> Vec<Need> {
        let mut needs = Vec::new();
        match android::find_android_sdk() {
            None => needs.push(Need::new(
                "The Android SDK",
                "Install it with Android Studio, or set ANDROID_HOME to its folder.",
            )),
            Some(sdk) if !has_ndk(&sdk) => needs.push(Need::new(
                "The Android NDK",
                "Install NDK 27 or later in Android Studio's SDK Manager, under SDK Tools.",
            )),
            Some(_) => {}
        }
        if java_version().is_none_or(|version| version < 17) {
            needs.push(Need::new(
                "Java 17 or later",
                "Install a JDK, or set JAVA_HOME to its folder.",
            ));
        }
        if android::find_gradle(&project(game)).is_err() {
            needs.push(Need::new("Gradle", "Install Gradle 9.4.1 or later."));
        }
        needs.extend(tools::rust_target(
            &game.root,
            AndroidAbi::Arm64V8a.rust_triple(),
        ));
        if release.signed && !has_signing(game) {
            let folder = project(game);
            needs.push(Need::new(
                "The upload key's signing.properties",
                format!(
                    "In {}, copy signing.properties.example to signing.properties and fill it in. If the folder is \
                     not there yet, `{}` writes it.",
                    folder.display(),
                    game.setup_command("android")
                ),
            ));
        }
        needs
    }

    fn prepare(&self, game: &GameInfo, _: &Release) -> Result<()> {
        devtools::android_gradle::write_project(&game.root, &game.package, None)?;
        follow_lock(game)
    }

    fn build(&self, game: &GameInfo, release: &Release, out: &Path) -> Result<Vec<Artifact>> {
        let options = BuildOptions {
            release: true,
            aab: true,
            abi: None,
            run: None,
            out: None,
        };
        let model_stage = ModelStage {
            root: &game.root,
            package: &game.package,
            dir: &game.dir,
            profile: L3d2Profile::MobileEtc2,
            targets: &["aarch64-linux-android"],
            env: &process_env,
        }
        .write()?;
        let bundle = android::build_with_model_stage(
            &game.root,
            &game.package,
            &options,
            model_stage.as_deref(),
        )?;
        let name = format!("{}-{}-{}.aab", game.name(), release.version, release.build);
        fs::copy(&bundle, out.join(&name))
            .with_context(|| format!("copying {}", bundle.display()))?;
        let signing = if has_signing(game) {
            Signing::Signed
        } else {
            Signing::Unsigned
        };
        Ok(vec![Artifact::new(name, "aab", signing)])
    }
}
