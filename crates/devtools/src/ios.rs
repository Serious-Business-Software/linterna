//! Package a game crate as an iOS app (F-142): `cargo xtask ios --run <simulator udid>` in a game's repository.
//!
//! The simulator build is signed ad hoc, which the simulator accepts. A device build is assembled but left unsigned;
//! to run on a phone, use the Xcode project in `ios/<Name>/`, where Xcode signs with the team in its untracked
//! `Config/Local.xcconfig`. An app bundle holds the game's executable, its `Info.plist` and its `PrivacyInfo.xcprivacy`.

use anyhow::{Context, Result, bail};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const IOS_MIN_VERSION: &str = "16.0";
/// The privacy manifest file in an iOS app bundle or generated Xcode project.
pub const PRIVACY_MANIFEST_FILE: &str = "PrivacyInfo.xcprivacy";

/// The privacy manifest of a Linterna app: no tracking, no collected data, and the required-reason APIs the engine
/// uses. File timestamps are read inside the app container (save and profile stores, content pack folders, and any
/// configured config or cloud-folder paths) with reason C617.1; system boot time is read by Rust timers and by
/// cpal's and wgpu's Metal host-time callbacks, with reason 35F9.1.
pub const PRIVACY_MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>NSPrivacyTracking</key>
    <false/>
    <key>NSPrivacyTrackingDomains</key>
    <array/>
    <key>NSPrivacyCollectedDataTypes</key>
    <array/>
    <key>NSPrivacyAccessedAPITypes</key>
    <array>
        <dict>
            <key>NSPrivacyAccessedAPIType</key>
            <string>NSPrivacyAccessedAPICategoryFileTimestamp</string>
            <key>NSPrivacyAccessedAPITypeReasons</key>
            <array>
                <string>C617.1</string>
            </array>
        </dict>
        <dict>
            <key>NSPrivacyAccessedAPIType</key>
            <string>NSPrivacyAccessedAPICategorySystemBootTime</string>
            <key>NSPrivacyAccessedAPITypeReasons</key>
            <array>
                <string>35F9.1</string>
            </array>
        </dict>
    </array>
</dict>
</plist>
"#;
/// One window scene whose delegate is `ios_native`'s `LinternaSceneDelegate`, which puts the game's window in it.
/// Apps built with the iOS 27 SDK fail to launch without a scene (F-155).
const SCENE_MANIFEST: &str = "    <key>UIApplicationSceneManifest</key>\n    <dict>\n        \
    <key>UIApplicationSupportsMultipleScenes</key>\n        <false/>\n        \
    <key>UISceneConfigurations</key>\n        <dict>\n            \
    <key>UIWindowSceneSessionRoleApplication</key>\n            <array>\n                <dict>\n                    \
    <key>UISceneConfigurationName</key>\n                    <string>Default</string>\n                    \
    <key>UISceneDelegateClassName</key>\n                    <string>LinternaSceneDelegate</string>\n                \
    </dict>\n            </array>\n        </dict>\n    </dict>\n";
const LANDSCAPE: [&str; 2] = [
    "UIInterfaceOrientationLandscapeLeft",
    "UIInterfaceOrientationLandscapeRight",
];
const ALL: [&str; 4] = [
    "UIInterfaceOrientationPortrait",
    "UIInterfaceOrientationPortraitUpsideDown",
    "UIInterfaceOrientationLandscapeLeft",
    "UIInterfaceOrientationLandscapeRight",
];

/// Which way up a game is played (M-32), from `orientation` under `[package.metadata.linterna]` in its manifest:
/// `"landscape"` (the default) or `"portrait"`. It must match the game's `Game::ORIENTATION`, which the runner locks
/// the window to; the Info.plist says what iOS may turn the screen to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Orientation {
    #[default]
    Landscape,
    Portrait,
}

impl Orientation {
    /// The Info.plist orientations for an iPhone and for an iPad (an iPhone is never upside down). An iPad's app lists
    /// all four, because its window can have any shape beside another app's. UIKit does not ask such an app which
    /// orientations it supports, so there the runner's own request does nothing and the game turns with the iPad.
    pub fn plist_values(self) -> [&'static [&'static str]; 2] {
        match self {
            Self::Landscape => [&LANDSCAPE, &ALL],
            Self::Portrait => [&["UIInterfaceOrientationPortrait"], &ALL],
        }
    }

    /// The orientation `package` asks for in `cargo metadata --format-version 1` output.
    pub fn from_metadata(metadata: &serde_json::Value, package: &str) -> Result<Orientation> {
        match &package_entry(metadata, package)?["metadata"]["linterna"]["orientation"] {
            serde_json::Value::Null => Ok(Orientation::Landscape),
            serde_json::Value::String(s) if s == "landscape" => Ok(Orientation::Landscape),
            serde_json::Value::String(s) if s == "portrait" => Ok(Orientation::Portrait),
            other => bail!(
                "{package}: package.metadata.linterna.orientation must be \"landscape\" or \"portrait\", not {other}"
            ),
        }
    }

    /// The orientation of `package` in the workspace at `root`, read with `cargo metadata`.
    pub fn of_package(root: &Path, package: &str) -> Result<Orientation> {
        Orientation::from_metadata(&cargo_metadata(root)?, package)
    }
}

/// What iOS tells a player when a game that takes `Inputs::motion` asks for the motion sensors: `motion` under
/// `[package.metadata.linterna]`, or `None` for a game that does not take it.
pub fn motion_text(metadata: &serde_json::Value, package: &str) -> Result<Option<String>> {
    usage_text(metadata, package, "motion")
}

/// What iOS tells a player when a game that takes `Inputs::face` asks for the camera: `camera` under
/// `[package.metadata.linterna]`, or `None` for a game that does not take it.
pub fn camera_text(metadata: &serde_json::Value, package: &str) -> Result<Option<String>> {
    usage_text(metadata, package, "camera")
}

fn usage_text(metadata: &serde_json::Value, package: &str, what: &str) -> Result<Option<String>> {
    match &package_entry(metadata, package)?["metadata"]["linterna"][what] {
        serde_json::Value::Null => Ok(None),
        serde_json::Value::String(s) if !s.trim().is_empty() => Ok(Some(s.clone())),
        other => bail!(
            "{package}: package.metadata.linterna.{what} must be the text that tells the player why, not {other}"
        ),
    }
}

/// Writes the key for more than 60 frames a second into the app's Info.plist, for a package that asks.
fn allow_fast_frames(root: &Path, package: &str, plist: &Path) -> Result<()> {
    if crate::frame_rate::wants_fastest(&cargo_metadata(root)?, package)? {
        let xml = crate::frame_rate::allow_fastest(&fs::read_to_string(plist)?)?;
        fs::write(plist, xml)?;
    }
    Ok(())
}

/// The workspace at `root` as `cargo metadata --no-deps --format-version 1` describes it.
pub fn cargo_metadata(root: &Path) -> Result<serde_json::Value> {
    let output = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
        .current_dir(root)
        .args(["metadata", "--no-deps", "--format-version", "1"])
        .stderr(Stdio::inherit())
        .output()
        .context("could not start cargo")?;
    if !output.status.success() {
        bail!("cargo metadata failed ({})", output.status);
    }
    Ok(serde_json::from_slice(&output.stdout)?)
}

/// The entry for `package` in `cargo metadata` output.
pub fn package_entry<'a>(
    metadata: &'a serde_json::Value,
    package: &str,
) -> Result<&'a serde_json::Value> {
    metadata["packages"]
        .as_array()
        .and_then(|all| all.iter().find(|p| p["name"] == package))
        .with_context(|| format!("no package {package} in the workspace"))
}

/// A game's version on the App Store (Q3-1). `marketing` (`MARKETING_VERSION`, the version players see) is the
/// package's version as cargo reports it: its own `version`, or the workspace's when it has `version.workspace =
/// true`. `build` (`CURRENT_PROJECT_VERSION`) is `ios_build` under `[package.metadata.linterna]`, 1 when unset; each
/// upload to App Store Connect needs a higher one (`cargo xtask ios <game> --bump-build`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IosVersion {
    /// The version players see, such as `1.2.0`.
    pub marketing: String,
    /// The build number, at least 1.
    pub build: u64,
}

impl IosVersion {
    /// The version of `package` in `cargo metadata --format-version 1` output.
    pub fn from_metadata(metadata: &serde_json::Value, package: &str) -> Result<IosVersion> {
        let found = package_entry(metadata, package)?;
        let marketing = found["version"]
            .as_str()
            .with_context(|| format!("{package} has no version"))?
            .to_string();
        let build = match &found["metadata"]["linterna"]["ios_build"] {
            serde_json::Value::Null => 1,
            value => match value.as_u64() {
                Some(n) if n >= 1 => n,
                _ => bail!(
                    "{package}: package.metadata.linterna.ios_build must be a whole number from 1, not {value}"
                ),
            },
        };
        Ok(IosVersion { marketing, build })
    }

    /// The version of `package` in the workspace at `root`, read with `cargo metadata`.
    pub fn of_package(root: &Path, package: &str) -> Result<IosVersion> {
        IosVersion::from_metadata(&cargo_metadata(root)?, package)
    }
}

/// Raises `ios_build` under `[package.metadata.linterna]` in `package`'s manifest by one (from 1 when unset) and
/// returns the new build number. Only that line changes, or one is added; the result is read back with `cargo
/// metadata`, and the manifest is put back as it was if it does not say the new number.
pub fn bump_build(root: &Path, package: &str) -> Result<u64> {
    let metadata = cargo_metadata(root)?;
    let build = IosVersion::from_metadata(&metadata, package)?.build + 1;
    let path = package_entry(&metadata, package)?["manifest_path"]
        .as_str()
        .map(PathBuf::from)
        .with_context(|| format!("cargo did not say where {package}'s manifest is"))?;
    let before =
        fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
    let line = format!("ios_build = {build}");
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
                let rest = lines[i].trim_start().strip_prefix("ios_build");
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
    match IosVersion::of_package(root, package) {
        Ok(read) if read.build == build => Ok(build),
        _ => {
            fs::write(&path, &before)?;
            bail!(
                "could not set ios_build = {build} in {}; set it by hand under [package.metadata.linterna]",
                path.display()
            )
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum IosTarget {
    Simulator,
    Device,
}

impl IosTarget {
    pub fn triple(self) -> &'static str {
        match self {
            Self::Simulator => "aarch64-apple-ios-sim",
            Self::Device => "aarch64-apple-ios",
        }
    }

    fn folder(self) -> &'static str {
        match self {
            Self::Simulator => "simulator",
            Self::Device => "device",
        }
    }
}

/// The Info.plist of an iOS game: landscape (or the orientation given to `to_xml_in`) on an iPhone, any shape on an
/// iPad, and resized when the system wants to.
pub struct IosPlist<'a> {
    pub name: &'a str,
    pub identifier: &'a str,
    pub executable: &'a str,
    pub version: &'a str,
}

impl IosPlist<'_> {
    pub fn to_xml(&self) -> String {
        self.to_xml_in(Orientation::Landscape)
    }

    /// The plist for a game played in `orientation`.
    pub fn to_xml_in(&self, orientation: Orientation) -> String {
        self.to_xml_with(orientation, None)
    }

    /// The plist for a game played in `orientation` that says `motion` when it asks for the motion sensors.
    pub fn to_xml_with(&self, orientation: Orientation, motion: Option<&str>) -> String {
        self.to_xml_asking(orientation, motion, None)
    }

    /// The plist for a game played in `orientation` that says `motion` when it asks for the motion sensors and
    /// `camera` when it asks for the camera.
    pub fn to_xml_asking(
        &self,
        orientation: Orientation,
        motion: Option<&str>,
        camera: Option<&str>,
    ) -> String {
        let mut xml = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
             <plist version=\"1.0\">\n<dict>\n",
        );
        for (key, value) in [
            ("CFBundleName", self.name),
            ("CFBundleDisplayName", self.name),
            ("CFBundleIdentifier", self.identifier),
            ("CFBundleExecutable", self.executable),
            ("CFBundleShortVersionString", self.version),
            ("CFBundleVersion", self.version),
            ("CFBundlePackageType", "APPL"),
            ("CFBundleInfoDictionaryVersion", "6.0"),
            ("MinimumOSVersion", IOS_MIN_VERSION),
        ] {
            xml.push_str(&format!(
                "    <key>{key}</key>\n    <string>{}</string>\n",
                escape(value)
            ));
        }
        let keys = [
            "UISupportedInterfaceOrientations",
            "UISupportedInterfaceOrientations~ipad",
        ];
        for (key, values) in keys.into_iter().zip(orientation.plist_values()) {
            let values: String = values
                .iter()
                .map(|o| format!("        <string>{o}</string>\n"))
                .collect();
            xml.push_str(&format!(
                "    <key>{key}</key>\n    <array>\n{values}    </array>\n"
            ));
        }
        xml.push_str(
            "    <key>UIDeviceFamily</key>\n    <array>\n        <integer>1</integer>\n        \
             <integer>2</integer>\n    </array>\n\
             \x20   <key>UIStatusBarHidden</key>\n    <true/>\n\
             \x20   <key>UILaunchScreen</key>\n    <dict/>\n",
        );
        xml.push_str(SCENE_MANIFEST);
        let asks = [
            ("NSMotionUsageDescription", motion),
            ("NSCameraUsageDescription", camera),
        ];
        for (key, text) in asks {
            if let Some(text) = text {
                xml.push_str(&format!(
                    "    <key>{key}</key>\n    <string>{}</string>\n",
                    escape(text)
                ));
            }
        }
        xml.push_str("</dict>\n</plist>\n");
        xml
    }
}

fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// `coin_rush` becomes `Coin Rush`.
pub fn display_name(package: &str) -> String {
    package
        .split(['_', '-'])
        .filter(|word| !word.is_empty())
        .map(|word| {
            let mut chars = word.chars();
            chars.next().map_or_else(String::new, |first| {
                first.to_uppercase().collect::<String>() + chars.as_str()
            })
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The bundle id under the company prefix: `coin_rush` is `dev.seriousbusiness.CoinRush`.
pub fn ios_bundle_identifier(package: &str) -> String {
    let name: String = display_name(package)
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect();
    format!("dev.seriousbusiness.{name}")
}

/// The app bundle, relative to the workspace root.
pub fn app_dir(package: &str, target: IosTarget) -> PathBuf {
    Path::new("dist/ios")
        .join(target.folder())
        .join(format!("{}.app", display_name(package)))
}

/// Writes the engine-wide privacy manifest into `dir`, an app bundle or generated Xcode project folder.
pub fn write_privacy_manifest(dir: &Path) -> Result<()> {
    let path = dir.join(PRIVACY_MANIFEST_FILE);
    fs::write(&path, PRIVACY_MANIFEST).with_context(|| format!("writing {}", path.display()))
}

/// Writes an app bundle's executable, privacy manifest and `Info.plist` into `app`.
pub fn write_app_bundle(
    app: &Path,
    binary: &Path,
    plist: &IosPlist<'_>,
    orientation: Orientation,
) -> Result<()> {
    fs::create_dir_all(app).with_context(|| format!("creating {}", app.display()))?;
    fs::copy(binary, app.join(plist.executable))
        .with_context(|| format!("copying {}", binary.display()))?;
    write_privacy_manifest(app)?;
    let info_path = app.join("Info.plist");
    fs::write(&info_path, plist.to_xml_in(orientation))
        .with_context(|| format!("writing {}", info_path.display()))?;
    Ok(())
}

fn build_binary(root: &Path, package: &str, target: IosTarget, release: bool) -> Result<PathBuf> {
    let mut args = vec![
        "build",
        "--locked",
        "--target",
        target.triple(),
        "-p",
        package,
    ];
    args.extend(["--bin", package, "--message-format=json-render-diagnostics"]);
    if release {
        args.push("--release");
    }
    let output = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
        .current_dir(root)
        .args(&args)
        .stderr(Stdio::inherit())
        .output()
        .context("could not start cargo")?;
    if !output.status.success() {
        bail!(
            "the {} build of {package} failed ({}); if the target is missing, run `rustup target add {}` for the \
             toolchain in rust-toolchain.toml",
            target.triple(),
            output.status,
            target.triple()
        );
    }
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .filter(|msg| msg["reason"] == "compiler-artifact" && msg["target"]["name"] == package)
        .find_map(|msg| msg["executable"].as_str().map(PathBuf::from))
        .with_context(|| format!("cargo did not report the {package} executable"))
}

fn run_tool(program: &str, args: &[&str]) -> Result<()> {
    let status = Command::new(program)
        .args(args)
        .status()
        .with_context(|| format!("could not start {program}"))?;
    if !status.success() {
        bail!("{program} {} failed ({status})", args.join(" "));
    }
    Ok(())
}

/// Builds `package` for `target`, writes the app bundle under `dist/ios/`, signs a simulator build ad hoc, and with
/// `run` installs and launches it on that booted simulator. Returns the bundle's path.
pub fn build(
    root: &Path,
    package: &str,
    target: IosTarget,
    release: bool,
    run: Option<&str>,
) -> Result<PathBuf> {
    if !cfg!(target_os = "macos") {
        bail!("building for iOS requires a macOS host with Xcode");
    }
    let binary = build_binary(root, package, target, release)?;
    let app = root.join(app_dir(package, target));
    let name = display_name(package);
    let identifier = ios_bundle_identifier(package);
    let version = IosVersion::of_package(root, package)?;
    let plist = IosPlist {
        name: &name,
        identifier: &identifier,
        executable: package,
        version: &version.marketing,
    };
    let orientation = Orientation::of_package(root, package)?;
    write_app_bundle(&app, &binary, &plist, orientation)?;
    let metadata = cargo_metadata(root)?;
    let motion = motion_text(&metadata, package)?;
    let camera = camera_text(&metadata, package)?;
    if motion.is_some() || camera.is_some() {
        let xml = plist.to_xml_asking(orientation, motion.as_deref(), camera.as_deref());
        fs::write(app.join("Info.plist"), xml)?;
    }
    allow_fast_frames(root, package, &app.join("Info.plist"))?;
    crate::assets::copy_videos(root, package, &app.join("videos"))?;
    let app_text = app.to_string_lossy().into_owned();
    println!("wrote {app_text}");
    match target {
        IosTarget::Simulator => run_tool("codesign", &["--force", "--sign", "-", &app_text])?,
        IosTarget::Device => println!(
            "left unsigned: open ios/{name}/{name}.xcodeproj in Xcode to sign {identifier} and run it on a device"
        ),
    }
    if let Some(udid) = run {
        if target == IosTarget::Device {
            bail!("--run installs on a simulator only");
        }
        run_tool("xcrun", &["simctl", "install", udid, &app_text])?;
        run_tool("xcrun", &["simctl", "launch", udid, &identifier])?;
    }
    Ok(app)
}
