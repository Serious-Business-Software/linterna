//! Running XcodeGen and Xcode on a generated project: what they need, the archive and the export.

use anyhow::{Context, Result, ensure};
use builders::{Artifact, GameInfo, Need, Release, Signing, tools};
use devtools::models3d_pack::{MODEL_STAGE_ENV, model_stage_rustflags};
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The export method for the App Store on every Apple platform.
pub(crate) const STORE: &str = "app-store-connect";

/// The programs the Apple builders run.
#[derive(Clone, Debug)]
pub struct Tools {
    /// Whether this machine is a Mac. Nothing here runs anywhere else.
    pub mac: bool,
    pub xcodebuild: PathBuf,
    pub xcodegen: PathBuf,
    /// Zips an app without losing its signature.
    pub ditto: PathBuf,
}

impl Default for Tools {
    fn default() -> Tools {
        Tools {
            mac: cfg!(target_os = "macos"),
            xcodebuild: "xcodebuild".into(),
            xcodegen: "xcodegen".into(),
            ditto: "ditto".into(),
        }
    }
}

/// One generated Xcode project and how it is released.
pub(crate) struct Project {
    /// The project, scheme and app name.
    pub name: String,
    pub dir: PathBuf,
    pub destination: &'static str,
    /// The export method, [`STORE`] or `developer-id`.
    pub method: &'static str,
    /// The extension of the exported file.
    pub product: &'static str,
    /// The command that writes the project.
    pub make: String,
}

impl Project {
    fn signing_file(&self) -> PathBuf {
        self.dir.join("Config/Local.xcconfig")
    }

    /// The owner's team id, from the untracked file that Xcode reads it from.
    fn team(&self) -> Option<String> {
        let text = fs::read_to_string(self.signing_file()).ok()?;
        let value = text.lines().find_map(|line| {
            let (key, value) = line.split_once('=')?;
            (key.trim() == "DEVELOPMENT_TEAM").then(|| value.trim().to_string())
        })?;
        let team = !value.is_empty() && value.chars().all(|c| c.is_ascii_alphanumeric());
        team.then_some(value)
    }
}

/// Whether `program`, a path or a name on the `PATH`, runs with `argument`.
fn runs(program: &Path, argument: &str) -> bool {
    let quiet = Command::new(program)
        .arg(argument)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    quiet.is_ok_and(|status| status.success())
}

fn run(program: &Path, dir: &Path, args: &[&OsStr]) -> Result<()> {
    run_with_env(program, dir, args, &[])
}

fn run_with_env(
    program: &Path,
    dir: &Path,
    args: &[&OsStr],
    envs: &[(&str, &OsStr)],
) -> Result<()> {
    let name = program.display();
    let mut cmd = Command::new(program);
    cmd.current_dir(dir).args(args);
    for &(k, v) in envs {
        cmd.env(k, v);
    }
    let status = cmd
        .status()
        .with_context(|| format!("could not start {name}"))?;
    ensure!(status.success(), "{name} failed ({status})");
    Ok(())
}

impl Tools {
    pub(crate) fn needs(
        &self,
        game: &GameInfo,
        release: &Release,
        project: &Project,
        targets: &[&str],
    ) -> Vec<Need> {
        if !self.mac {
            let fix =
                "Release from a Mac with Xcode, or leave this platform out with `--platform`.";
            return vec![Need::new("A Mac", fix)];
        }
        let mut needs = Vec::new();
        if !runs(&self.xcodebuild, "-version") {
            let fix = "Install Xcode, open it once, and select it with `sudo xcode-select -s`.";
            needs.push(Need::new("Xcode", fix));
        }
        if !runs(&self.xcodegen, "--version") {
            needs.push(Need::new("XcodeGen", "Run `brew install xcodegen`."));
        }
        needs.extend(
            targets
                .iter()
                .filter_map(|t| tools::rust_target_for_script(&game.root, t)),
        );
        if release.signed && project.team().is_none() {
            let fix = format!(
                "Copy Local.xcconfig.example to {} and set DEVELOPMENT_TEAM in it. If the folder is not there yet, \
                 `{}` writes it.",
                project.signing_file().display(),
                project.make
            );
            needs.push(Need::new("Your Apple developer team id", fix));
        }
        let icon = project.dir.join("Assets.xcassets/AppIcon.appiconset");
        if release.signed && project.method == STORE && !icon.is_dir() {
            let fix = format!("Add an AppIcon set at {}.", icon.display());
            needs.push(Need::new("An app icon, which the store requires", fix));
        }
        needs
    }

    /// Runs XcodeGen on the project's spec, and keeps the owner's team and Xcode's window state out of git.
    pub(crate) fn generate(&self, project: &Project) -> Result<()> {
        let ignore = project.dir.join(".gitignore");
        if !ignore.exists() {
            fs::write(&ignore, "xcuserdata/\nConfig/Local.xcconfig\n")?;
        }
        let args = ["generate", "--quiet"].map(OsStr::new);
        run(&self.xcodegen, &project.dir, &args)
    }

    /// Archives the project and, for a signed release, exports it for its store.
    pub(crate) fn build(
        &self,
        project: &Project,
        release: &Release,
        out: &Path,
        model_stage: Option<&Path>,
    ) -> Result<Artifact> {
        let label = format!("{}-{}-{}", project.name, release.version, release.build);
        let work = out.join("work");
        fs::create_dir_all(&work)?;
        let archive = if release.signed { &work } else { out }.join(format!("{label}.xcarchive"));
        let file = project.dir.join(format!("{}.xcodeproj", project.name));
        let derived = work.join("derived");
        let mut args: Vec<&OsStr> = vec!["-project".as_ref(), file.as_ref()];
        args.extend(["-scheme", &project.name, "-configuration", "Release"].map(OsStr::new));
        args.extend(["-destination", project.destination].map(OsStr::new));
        args.extend::<[&OsStr; 2]>(["-archivePath".as_ref(), archive.as_ref()]);
        args.extend::<[&OsStr; 2]>(["-derivedDataPath".as_ref(), derived.as_ref()]);
        args.push(OsStr::new(if release.signed {
            "-allowProvisioningUpdates"
        } else {
            "CODE_SIGNING_ALLOWED=NO"
        }));
        args.push("archive".as_ref());
        match model_stage {
            Some(stage_dir) => {
                let existing = std::env::var("RUSTFLAGS").ok();
                let rustflags = model_stage_rustflags(existing.as_deref());
                run_with_env(
                    &self.xcodebuild,
                    &project.dir,
                    &args,
                    &[
                        (MODEL_STAGE_ENV, stage_dir.as_os_str()),
                        ("RUSTFLAGS", OsStr::new(&rustflags)),
                    ],
                )?;
            }
            None => run(&self.xcodebuild, &project.dir, &args)?,
        }
        let artifact = if release.signed {
            let made = self.export(project, &archive, &work)?;
            // An app is a folder, so a direct download travels as a zip.
            let zipped = project.product == "app";
            let kind = if zipped { "zip" } else { project.product };
            let name = format!("{label}.{kind}");
            let file = out.join(&name);
            if zipped {
                let mut args = ["-c", "-k", "--keepParent"].map(OsStr::new).to_vec();
                args.extend::<[&OsStr; 2]>([made.as_ref(), file.as_ref()]);
                run(&self.ditto, &project.dir, &args)?;
            } else {
                fs::rename(&made, &file).with_context(|| format!("moving {}", made.display()))?;
            }
            Artifact::new(name, kind, Signing::Signed)
        } else {
            Artifact::new(format!("{label}.xcarchive"), "xcarchive", Signing::Unsigned)
        };
        fs::remove_dir_all(&work)?;
        Ok(artifact)
    }

    /// Exports a signed archive and returns the one file of the project's kind that Xcode made.
    fn export(&self, project: &Project, archive: &Path, work: &Path) -> Result<PathBuf> {
        let team = project.team().context("the project has no team id")?;
        let options = work.join("ExportOptions.plist");
        fs::write(&options, export_options(project.method, &team))?;
        let exported = work.join("export");
        let args: [&OsStr; 8] = [
            "-exportArchive".as_ref(),
            "-archivePath".as_ref(),
            archive.as_ref(),
            "-exportPath".as_ref(),
            exported.as_ref(),
            "-exportOptionsPlist".as_ref(),
            options.as_ref(),
            "-allowProvisioningUpdates".as_ref(),
        ];
        run(&self.xcodebuild, &project.dir, &args)?;
        let entries = fs::read_dir(&exported).context("Xcode exported nothing")?;
        let ours = |p: &PathBuf| p.extension().is_some_and(|e| e == project.product);
        let mut made = entries.flatten().map(|e| e.path()).filter(ours);
        made.next()
            .with_context(|| format!("Xcode exported no .{} file", project.product))
    }
}

/// The export options. Xcode exports without uploading, and leaves the version and build number alone: it would
/// otherwise raise the build number past the one the other platforms have.
fn export_options(method: &str, team: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n<dict>\n\
         \x20   <key>method</key>\n    <string>{method}</string>\n\
         \x20   <key>destination</key>\n    <string>export</string>\n\
         \x20   <key>signingStyle</key>\n    <string>automatic</string>\n\
         \x20   <key>teamID</key>\n    <string>{team}</string>\n\
         \x20   <key>manageAppVersionAndBuildNumber</key>\n    <false/>\n\
         </dict>\n</plist>\n"
    )
}
