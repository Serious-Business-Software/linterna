//! The Xcode project for running a game on an iPhone or iPad (F-162): `cargo xtask ios <package> --xcode` writes an
//! XcodeGen spec and a build script into `ios/<Name>/` (or `--out <dir>`) and runs `xcodegen` there, which makes the
//! `.xcodeproj` and `Info.plist`. There are no Swift sources; the Run Script phase builds the game with cargo. The
//! project signs with the owner's team and the bundle id from [`ios_bundle_identifier`].
//!
//! `ios/<Name>/` is committed (so the project opens from a known place and its signing settings are shared), and the
//! generator is the only thing that writes it: regenerating must not lose anything.

use crate::ios::{IosVersion, Orientation, display_name, ios_bundle_identifier};
use anyhow::{Context, Result, bail};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

/// The owner's Apple developer team.
pub const TEAM: &str = "$(DEVELOPMENT_TEAM)";

const PROJECT_YML: &str = "# Xcode project for running {DISPLAY} on an iPhone or iPad, written by `cargo xtask ios {PACKAGE} --xcode` (F-162),
# which also runs `xcodegen` here. Change the generator in xtask/src/ios_xcode.rs rather than this file.
# There are no Swift or Objective-C sources: a Run Script phase builds the Rust binary with cargo and puts it in the
# app as its executable, and Xcode does the rest (Info.plist, signing, install and launch).
name: {NAME}
options:
  bundleIdPrefix: dev.seriousbusiness
  deploymentTarget:
    iOS: \"16.0\"
settings:
  base:
    DEVELOPMENT_TEAM: {TEAM}
    CODE_SIGN_STYLE: Automatic
targets:
  {NAME}:
    type: application
    platform: iOS
    deploymentTarget: \"16.0\"
    info:
      path: Info.plist
      properties:
        CFBundleDisplayName: {DISPLAY}
        CFBundleShortVersionString: $(MARKETING_VERSION)
        CFBundleVersion: $(CURRENT_PROJECT_VERSION)
        ITSAppUsesNonExemptEncryption: false
        LSRequiresIPhoneOS: true
        UILaunchScreen: {}
        # Apps built with the iOS 27 SDK must adopt scenes or they fail to launch; ios_native's
        # LinternaSceneDelegate puts the game's window in the scene (F-155).
        UIApplicationSceneManifest:
          UIApplicationSupportsMultipleScenes: false
          UISceneConfigurations:
            UIWindowSceneSessionRoleApplication:
              - UISceneConfigurationName: Default
                UISceneDelegateClassName: LinternaSceneDelegate
        UIRequiresFullScreen: true
        UIStatusBarHidden: true
        UISupportedInterfaceOrientations:
{PHONE_ORIENTATIONS}        UISupportedInterfaceOrientations~ipad:
{PAD_ORIENTATIONS}    settings:
      base:
        PRODUCT_BUNDLE_IDENTIFIER: {ID}
        PRODUCT_NAME: {NAME}
        TARGETED_DEVICE_FAMILY: \"1,2\"
        MARKETING_VERSION: \"{VERSION}\"
        CURRENT_PROJECT_VERSION: \"{BUILD}\"
        # The script writes the binary cargo builds into the shared target folder at the repository root, outside
        # what Xcode's user script sandbox allows, so the sandbox is off for this target.
        ENABLE_USER_SCRIPT_SANDBOXING: NO
        # Xcode links nothing itself, so there is no dSYM to make; the Rust binary keeps its own symbols.
        DEBUG_INFORMATION_FORMAT: dwarf
    preBuildScripts:
      - name: Build the Rust game with cargo
        basedOnDependencyAnalysis: false
        script: exec \"$SRCROOT/build-rust.sh\"
    scheme: {}
";

const BUILD_SCRIPT: &str = "#!/bin/sh
# Builds the {DISPLAY} binary with cargo for the platform Xcode is building, and puts it in the app bundle as its
# executable. Run by the Xcode target's Run Script phase (see project.yml); written by `cargo xtask ios {PACKAGE} --xcode`.
set -eu

case \"$PLATFORM_NAME\" in
    iphoneos) triple=aarch64-apple-ios ;;
    iphonesimulator) triple=aarch64-apple-ios-sim ;;
    *) echo \"error: {DISPLAY} builds for iOS devices and simulators, not $PLATFORM_NAME\" >&2; exit 1 ;;
esac
case \"$CONFIGURATION\" in
    Release) profile=release; release_flag=--release ;;
    *) profile=debug; release_flag= ;;
esac
root=$(cd \"$SRCROOT/{ROOT}\" && pwd)

# Xcode's environment is set up for the iOS SDK (SDKROOT, compiler flags and so on). Cargo also builds host code
# (build scripts and proc macros) for the Mac, which those settings break, so cargo runs in a clean environment with
# only what it needs: rustup and cargo from ~/.cargo/bin, the selected Xcode, and the deployment target, which rustc
# reads for the iOS link. The toolchain is the one pinned in rust-toolchain.toml.
env -i \\
    HOME=\"$HOME\" \\
    USER=\"${USER:-}\" \\
    PATH=\"$HOME/.cargo/bin:/usr/bin:/bin:/usr/sbin:/sbin\" \\
    DEVELOPER_DIR=\"$DEVELOPER_DIR\" \\
    IPHONEOS_DEPLOYMENT_TARGET=\"$IPHONEOS_DEPLOYMENT_TARGET\" \\
    TERM=dumb \\
    sh -c 'cd \"$1\" && cargo build --locked -p {PACKAGE} --bin {PACKAGE} --target \"$2\" $3' \\
    sh \"$root\" \"$triple\" \"$release_flag\"

mkdir -p \"$TARGET_BUILD_DIR/$CONTENTS_FOLDER_PATH\"
cp \"$root/target/$triple/$profile/{PACKAGE}\" \"$TARGET_BUILD_DIR/$EXECUTABLE_PATH\"
";

/// The generated files for one game.
pub struct XcodeProject {
    package: String,
    name: String,
    display: String,
    identifier: String,
    root: String,
    orientation: Orientation,
    version: IosVersion,
}

impl XcodeProject {
    /// The project for `package`, whose folder reaches the repository root by the relative path `root`.
    pub fn new(package: &str, root: &str) -> XcodeProject {
        let display = display_name(package);
        XcodeProject {
            package: package.to_string(),
            name: display
                .chars()
                .filter(char::is_ascii_alphanumeric)
                .collect(),
            display,
            identifier: ios_bundle_identifier(package),
            root: root.to_string(),
            orientation: Orientation::Landscape,
            version: IosVersion {
                marketing: env!("CARGO_PKG_VERSION").to_string(),
                build: 1,
            },
        }
    }

    /// The same project at `version` (the workspace version and build 1 unless changed).
    pub fn with_version(mut self, version: &IosVersion) -> XcodeProject {
        self.version = version.clone();
        self
    }

    /// The same project for a game played in `orientation` (landscape unless changed).
    pub fn with_orientation(mut self, orientation: Orientation) -> XcodeProject {
        self.orientation = orientation;
        self
    }

    /// The project, target and app name: `coin_rush` is `CoinRush`.
    pub fn name(&self) -> &str {
        &self.name
    }

    fn fill(&self, template: &str) -> String {
        let [phone, pad] = self.orientation.plist_values().map(|values| {
            values
                .iter()
                .map(|o| format!("          - {o}\n"))
                .collect::<String>()
        });
        template
            .replace("{PHONE_ORIENTATIONS}", &phone)
            .replace("{PAD_ORIENTATIONS}", &pad)
            .replace("{NAME}", &self.name)
            .replace("{DISPLAY}", &self.display)
            .replace("{PACKAGE}", &self.package)
            .replace("{ID}", &self.identifier)
            .replace("{TEAM}", TEAM)
            .replace("{VERSION}", &self.version.marketing)
            .replace("{BUILD}", &self.version.build.to_string())
            .replace("{ROOT}", &self.root)
    }

    /// The XcodeGen spec, `project.yml`.
    pub fn project_yml(&self) -> String {
        self.fill(PROJECT_YML)
    }

    /// The Run Script, `build-rust.sh`.
    pub fn build_script(&self) -> String {
        self.fill(BUILD_SCRIPT)
    }
}

/// The relative path from `dir` (inside `root`) back up to `root`.
fn path_to_root(root: &Path, dir: &Path) -> Result<String> {
    let inside = dir
        .strip_prefix(root)
        .with_context(|| format!("{} is not inside the repository", dir.display()))?;
    let depth = inside
        .components()
        .filter(|c| matches!(c, Component::Normal(_)))
        .count();
    if depth == 0 {
        bail!("the project needs its own folder, not the repository root");
    }
    Ok(vec![".."; depth].join("/"))
}

/// Writes the project for `package` into `out` (default `ios/<Name>/`, relative to the repository root) and runs
/// `xcodegen` there. Returns the `.xcodeproj` path.
pub fn generate(root: &Path, package: &str, out: Option<&Path>) -> Result<PathBuf> {
    let name = XcodeProject::new(package, "").name().to_string();
    let dir = match out {
        Some(out) if out.is_absolute() => out.to_path_buf(),
        Some(out) => root.join(out),
        None => root.join("ios").join(&name),
    };
    let project = XcodeProject::new(package, &path_to_root(root, &dir)?)
        .with_orientation(Orientation::of_package(root, package)?)
        .with_version(&IosVersion::of_package(root, package)?);
    fs::create_dir_all(&dir)?;
    fs::write(dir.join("project.yml"), project.project_yml())?;
    let script = dir.join("build-rust.sh");
    fs::write(&script, project.build_script())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755))?;
    }
    let status = Command::new("xcodegen")
        .args(["generate", "--quiet"])
        .current_dir(&dir)
        .status()
        .context("could not start xcodegen (install it with `brew install xcodegen`)")?;
    if !status.success() {
        bail!("xcodegen failed ({status})");
    }
    let xcodeproj = dir.join(format!("{name}.xcodeproj"));
    println!("wrote {}", xcodeproj.display());
    Ok(xcodeproj)
}
