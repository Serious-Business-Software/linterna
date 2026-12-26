//! The Xcode project for running a game on an iPhone or iPad (F-162): `cargo xtask ios <package> --xcode` writes an
//! XcodeGen spec, a privacy manifest and a build script into `ios/<Name>/` (or `--out <dir>`) and runs `xcodegen`
//! there, which makes the `.xcodeproj` and `Info.plist`. There are no Swift sources; the Run Script phase builds the
//! game with cargo. The bundle id comes from [`ios_bundle_identifier`]. No team is written anywhere:
//! `Config/Base.xcconfig` leaves `DEVELOPMENT_TEAM` empty and includes `Config/Local.xcconfig` if it exists, which
//! each checkout makes from `Config/Local.xcconfig.example` and git ignores.
//!
//! `ios/<Name>/` is committed (so the project opens from a known place), and the generator is the only thing that
//! writes it: regenerating must not lose anything.

use crate::apple_social::{self, GameCenter};
use crate::apple_store::{self, StoreParts};
use crate::ios::{
    IosVersion, Orientation, PRIVACY_MANIFEST_FILE, camera_text, cargo_metadata, display_name,
    ios_bundle_identifier, motion_text, package_entry, write_privacy_manifest,
};
use anyhow::{Context, Result, bail};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

const PROJECT_YML: &str = "# Xcode project for running {DISPLAY} on an iPhone or iPad, written by `cargo xtask ios {PACKAGE} --xcode` (F-162),
# which also runs `xcodegen` here. Change the generator in devtools/src/ios_xcode.rs rather than this file.
# There are no Swift or Objective-C sources: a Run Script phase builds the Rust binary with cargo and puts it in the
# app as its executable, and Xcode does the rest (Info.plist, signing, install and launch).
name: {NAME}
options:
  bundleIdPrefix: dev.seriousbusiness
  deploymentTarget:
    iOS: \"16.0\"
# The signing team is in Config/Local.xcconfig, which Base.xcconfig includes and git ignores.
configFiles:
  Debug: Config/Base.xcconfig
  Release: Config/Base.xcconfig
settings:
  base:
    CODE_SIGN_STYLE: Automatic
targets:
  {NAME}:
    type: application
    platform: iOS
    deploymentTarget: \"16.0\"
{SOURCES}{DEPENDENCIES}    info:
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
        UIStatusBarHidden: true
        UISupportedInterfaceOrientations:
{PHONE_ORIENTATIONS}        UISupportedInterfaceOrientations~ipad:
{PAD_ORIENTATIONS}{FRAME_RATE}{ASKS}    settings:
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
{ENTITLEMENTS}{ASSET_SETTINGS}    preBuildScripts:
      - name: Build the Rust game with cargo
        basedOnDependencyAnalysis: false
        outputFiles:
          - \"$(TARGET_BUILD_DIR)/$(EXECUTABLE_PATH)\"
        script: exec \"$SRCROOT/build-rust.sh\"
{SCHEME}{STORE_TARGET}";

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
# reads for the iOS link, and the SSH agent, for fetching git dependencies. The toolchain is the one pinned in
# rust-toolchain.toml.
run_cargo() {
    env -i \\
        HOME=\"$HOME\" \\
        USER=\"${USER:-}\" \\
        PATH=\"$HOME/.cargo/bin:/usr/bin:/bin:/usr/sbin:/sbin\" \\
        DEVELOPER_DIR=\"$DEVELOPER_DIR\" \\
        IPHONEOS_DEPLOYMENT_TARGET=\"$IPHONEOS_DEPLOYMENT_TARGET\" \\
        TERM=dumb \\
        SSH_AUTH_SOCK=\"${SSH_AUTH_SOCK:-}\" \\
        ${1+\"$@\"} \\
        sh -c 'cd \"$1\" && cargo build --locked -p {PACKAGE} --bin {PACKAGE} --target \"$2\" $3' \\
        sh \"$root\" \"$triple\" \"$release_flag\"
}
if [ -n \"${LINTERNA_MODEL_STAGE:-}\" ] && [ -n \"${RUSTFLAGS:-}\" ]; then
    run_cargo \"LINTERNA_MODEL_STAGE=$LINTERNA_MODEL_STAGE\" \"RUSTFLAGS=$RUSTFLAGS\"
elif [ -n \"${LINTERNA_MODEL_STAGE:-}\" ]; then
    run_cargo \"LINTERNA_MODEL_STAGE=$LINTERNA_MODEL_STAGE\"
else
    run_cargo
fi

mkdir -p \"$TARGET_BUILD_DIR/$CONTENTS_FOLDER_PATH\"
cp \"$root/target/$triple/$profile/{PACKAGE}\" \"$TARGET_BUILD_DIR/$EXECUTABLE_PATH\"
{VIDEOS}";

const BASE_XCCONFIG: &str = "// Build settings for {DISPLAY}, written by `cargo xtask ios {PACKAGE} --xcode`. No team is kept in the
// repository: copy Local.xcconfig.example to Local.xcconfig (which git ignores) and put yours there.
DEVELOPMENT_TEAM =
#include? \"Local.xcconfig\"
";

const LOCAL_XCCONFIG_EXAMPLE: &str =
    "// Copy to Local.xcconfig, which git ignores, and set your Apple developer team id.
DEVELOPMENT_TEAM = YOUR_TEAM_ID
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
    /// What iOS says when the game asks for the motion sensors.
    motion: Option<String>,
    /// What iOS says when the game asks for the camera.
    camera: Option<String>,
    fastest_frames: bool,
    has_assets: bool,
    store: StoreParts,
    game_center: Option<GameCenter>,
    videos: Vec<String>,
    /// The folder the clips are in, relative to the repository root.
    video_dir: Option<String>,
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
            motion: None,
            camera: None,
            fastest_frames: false,
            has_assets: false,
            store: StoreParts::new(false, Path::new(""), "iOS", "16.0", ""),
            game_center: None,
            videos: Vec::new(),
            video_dir: None,
        }
    }

    /// Includes `Assets.xcassets` (for `AppIcon`) when present in the project directory.
    pub fn with_assets(mut self, has_assets: bool) -> XcodeProject {
        self.has_assets = has_assets;
        self
    }

    /// The same project with the services framework, for the project folder `dir`.
    pub fn with_store(mut self, framework: bool, dir: &Path) -> XcodeProject {
        self.store = StoreParts::new(framework, dir, "iOS", "16.0", &self.identifier);
        self
    }

    /// The same project with Game Center: its entitlement, and the text about friends if the game has one.
    pub fn with_game_center(mut self, game_center: Option<GameCenter>) -> XcodeProject {
        self.game_center = game_center;
        self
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

    /// The same project with the text iOS shows when the game asks for the motion sensors.
    pub fn with_motion(mut self, text: Option<String>) -> XcodeProject {
        self.motion = text;
        self
    }

    /// The same project with the text iOS shows when the game asks for the camera.
    pub fn with_camera(mut self, text: Option<String>) -> XcodeProject {
        self.camera = text;
        self
    }

    /// The same project allowed more than 60 frames a second on an iPhone.
    pub fn with_fastest_frames(mut self, fastest: bool) -> XcodeProject {
        self.fastest_frames = fastest;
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
        let privacy_manifest =
            format!("      - path: {PRIVACY_MANIFEST_FILE}\n        buildPhase: resources\n");
        let sources = if self.has_assets {
            format!("    sources:\n      - path: Assets.xcassets\n{privacy_manifest}")
        } else {
            format!("    sources:\n{privacy_manifest}")
        };
        let asset_settings = if self.has_assets {
            "        ASSETCATALOG_COMPILER_APPICON_NAME: AppIcon\n"
        } else {
            ""
        };
        let entitlements = match &self.game_center {
            Some(_) => "        CODE_SIGN_ENTITLEMENTS: Config/{NAME}.entitlements\n",
            None => "",
        };
        template
            .replace("{ENTITLEMENTS}", entitlements)
            .replace("{DEPENDENCIES}", &self.store.dependencies)
            .replace("{SCHEME}", &self.store.scheme)
            .replace("{STORE_TARGET}", &self.store.target)
            .replace("{SOURCES}", &sources)
            .replace("{ASSET_SETTINGS}", asset_settings)
            .replace("{PHONE_ORIENTATIONS}", &phone)
            .replace("{PAD_ORIENTATIONS}", &pad)
            .replace("{NAME}", &self.name)
            .replace("{DISPLAY}", &self.display)
            .replace("{PACKAGE}", &self.package)
            .replace("{ID}", &self.identifier)
            .replace("{VERSION}", &self.version.marketing)
            .replace("{BUILD}", &self.version.build.to_string())
            .replace("{ROOT}", &self.root)
    }

    /// The clips the build script copies into the app, each relative to the game's `videos` folder.
    pub fn with_videos(mut self, videos: Vec<String>) -> XcodeProject {
        self.videos = videos;
        self
    }

    /// Where the clips are, relative to the repository root, when not `crates/<package>/videos`.
    pub fn with_video_dir(mut self, dir: String) -> XcodeProject {
        self.video_dir = Some(dir);
        self
    }

    /// The build script's lines for the clips; nothing for a game without videos.
    fn copy_videos(&self) -> String {
        let dir = match &self.video_dir {
            Some(dir) => dir.clone(),
            None => format!("crates/{}/videos", self.package),
        };
        crate::assets::video_copy_script(&dir, &self.videos, "CONTENTS_FOLDER_PATH")
    }

    /// The XcodeGen spec, `project.yml`.
    pub fn project_yml(&self) -> String {
        // Filled last, so nothing in the text is taken for a placeholder. A JSON string is a YAML one too.
        let asks = [("Motion", &self.motion), ("Camera", &self.camera)];
        let asks = asks.map(|(what, text)| {
            let text = serde_json::Value::from(text.as_deref()?);
            Some(format!("        NS{what}UsageDescription: {text}\n"))
        });
        let friends = self.game_center.as_ref().map(GameCenter::plist_line);
        let asks = asks.into_iter().flatten().chain(friends);
        let rate = self.fastest_frames.then(crate::frame_rate::project_line);
        self.fill(PROJECT_YML)
            .replace("{FRAME_RATE}", &rate.unwrap_or_default())
            .replace("{ASKS}", &asks.collect::<String>())
    }

    /// The Run Script, `build-rust.sh`.
    pub fn build_script(&self) -> String {
        // Filled last, so nothing in a clip's name is taken for a placeholder.
        self.fill(BUILD_SCRIPT)
            .replace("{VIDEOS}", &self.copy_videos())
    }

    /// `Config/Base.xcconfig`: an empty team, then the untracked `Local.xcconfig` if there is one.
    pub fn base_xcconfig(&self) -> String {
        self.fill(BASE_XCCONFIG)
    }

    /// `Config/Local.xcconfig.example`: the one line each checkout fills in.
    pub fn local_xcconfig_example(&self) -> String {
        LOCAL_XCCONFIG_EXAMPLE.to_string()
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
    let (dir, name) = write_spec(root, package, out)?;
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

/// Writes what [`generate`] hands to `xcodegen`: `project.yml`, `PrivacyInfo.xcprivacy`, `build-rust.sh`,
/// `Config/Base.xcconfig` and `Config/Local.xcconfig.example`. Returns the folder and the project name.
pub fn write_spec(root: &Path, package: &str, out: Option<&Path>) -> Result<(PathBuf, String)> {
    let name = XcodeProject::new(package, "").name().to_string();
    let dir = match out {
        Some(out) if out.is_absolute() => out.to_path_buf(),
        Some(out) => root.join(out),
        None => root.join("ios").join(&name),
    };
    let metadata = cargo_metadata(root)?;
    let settings = &package_entry(&metadata, package)?["metadata"]["linterna"];
    let sells = apple_store::sells(settings.get("services"));
    let game_center = GameCenter::of(|key| settings.get(key))?;
    let clips = crate::assets::game_dir(root, package).join("videos");
    let videos = crate::assets::video_files(root, package)?
        .iter()
        .map(|clip| Ok(clip.strip_prefix(&clips)?.to_string_lossy().into_owned()))
        .collect::<Result<_>>()?;
    let project = XcodeProject::new(package, &path_to_root(root, &dir)?)
        .with_orientation(Orientation::of_package(root, package)?)
        .with_version(&IosVersion::of_package(root, package)?)
        .with_motion(motion_text(&metadata, package)?)
        .with_camera(camera_text(&metadata, package)?)
        .with_fastest_frames(crate::frame_rate::wants_fastest(&metadata, package)?)
        .with_assets(dir.join("Assets.xcassets").is_dir())
        .with_video_dir(clips.strip_prefix(root)?.to_string_lossy().into_owned())
        .with_videos(videos)
        .with_store(sells || game_center.is_some(), &dir)
        .with_game_center(game_center.clone());
    fs::create_dir_all(&dir)?;
    write_privacy_manifest(&dir)?;
    apple_store::write_source(&dir, sells)?;
    apple_social::write_source(&dir, game_center.as_ref())?;
    fs::write(dir.join("project.yml"), project.project_yml())?;
    let script = dir.join("build-rust.sh");
    fs::write(&script, project.build_script())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755))?;
    }
    fs::create_dir_all(dir.join("Config"))?;
    if game_center.is_some() {
        let file = dir.join(format!("Config/{name}.entitlements"));
        let keys = [apple_social::ENTITLEMENT];
        apple_social::write_entitlements(&file, apple_social::IOS_ENTITLEMENTS, &keys)?;
    }
    fs::write(dir.join("Config/Base.xcconfig"), project.base_xcconfig())?;
    fs::write(
        dir.join("Config/Local.xcconfig.example"),
        project.local_xcconfig_example(),
    )?;
    Ok((dir, name))
}
