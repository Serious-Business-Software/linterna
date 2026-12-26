//! The Xcode project for a game on the Mac, `mac/<Name>/`: the counterpart of `devtools::ios_xcode`. A Run Script builds
//! the game with cargo for both kinds of Mac chip; Xcode makes the app around it and signs it.

use anyhow::{Context, Result};
use builders::{GameInfo, Release};
use devtools::apple_social::{self, GameCenter};
use devtools::apple_store::{self, StoreParts};
use devtools::ios::ios_bundle_identifier;
use std::fs;
use std::path::Path;

/// Apple silicon and Intel.
pub const TARGETS: [&str; 2] = ["aarch64-apple-darwin", "x86_64-apple-darwin"];

const PROJECT_YML: &str = "# Xcode project for {DISPLAY} on the Mac, written by `cargo xtask release`, which also runs `xcodegen` here. Change the
# generator, build_apple/src/mac_xcode.rs, rather than this file. Config/{NAME}.entitlements is the game's own.
name: {NAME}
options:
  bundleIdPrefix: dev.seriousbusiness
  deploymentTarget:
    macOS: \"13.0\"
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
    platform: macOS
    deploymentTarget: \"13.0\"
{SOURCES}{DEPENDENCIES}    info:
      path: Info.plist
      properties:
        CFBundleDisplayName: {DISPLAY}
        CFBundleShortVersionString: $(MARKETING_VERSION)
        CFBundleVersion: $(CURRENT_PROJECT_VERSION)
        ITSAppUsesNonExemptEncryption: false
        LSApplicationCategoryType: public.app-category.games
        NSHighResolutionCapable: true
{FRIENDS}    settings:
      base:
        PRODUCT_BUNDLE_IDENTIFIER: {ID}
        PRODUCT_NAME: {NAME}
        MARKETING_VERSION: \"{VERSION}\"
        CURRENT_PROJECT_VERSION: \"{BUILD}\"
        CODE_SIGN_ENTITLEMENTS: Config/{NAME}.entitlements
        ENABLE_HARDENED_RUNTIME: YES
        # The script writes into the shared target folder at the repository root, outside Xcode's script sandbox.
        ENABLE_USER_SCRIPT_SANDBOXING: NO
        # Xcode links nothing itself, so there is no dSYM to make; the Rust binary keeps its own symbols.
        DEBUG_INFORMATION_FORMAT: dwarf
{ASSET_SETTINGS}    preBuildScripts:
      - name: Build the Rust game with cargo
        basedOnDependencyAnalysis: false
        outputFiles:
          - \"$(TARGET_BUILD_DIR)/$(EXECUTABLE_PATH)\"
        script: exec \"$SRCROOT/build-rust.sh\"
{SCHEME}{STORE_TARGET}";

const BUILD_SCRIPT: &str = "#!/bin/sh
# Builds the {DISPLAY} binary with cargo and puts it in the app as its executable: for both kinds of Mac chip in a
# release, for this Mac alone otherwise. Run by the Xcode target's Run Script phase; written by `cargo xtask release`.
set -eu

case \"$CONFIGURATION\" in
    Release) profile=release; release_flag=--release; triples=\"{TARGETS}\" ;;
    *) profile=debug; release_flag=; triples=$(uname -m | sed 's/arm64/aarch64/')-apple-darwin ;;
esac
root=$(cd \"$SRCROOT/{ROOT}\" && pwd)

# Cargo runs in a clean environment, because Xcode's settings break the build scripts it also runs. Release builds are
# not stripped: the macOS 27 loader refuses stripped proc-macro libraries.
run_cargo() {
    env -i \\
        HOME=\"$HOME\" \\
        USER=\"${USER:-}\" \\
        PATH=\"$HOME/.cargo/bin:/usr/bin:/bin:/usr/sbin:/sbin\" \\
        DEVELOPER_DIR=\"$DEVELOPER_DIR\" \\
        MACOSX_DEPLOYMENT_TARGET=\"$MACOSX_DEPLOYMENT_TARGET\" \\
        CARGO_PROFILE_RELEASE_STRIP=none \\
        TERM=dumb \\
        SSH_AUTH_SOCK=\"${SSH_AUTH_SOCK:-}\" \\
        ${1+\"$@\"} \\
        sh -c 'cd \"$1\" && cargo build --locked -p {PACKAGE} --bin {PACKAGE} --target \"$2\" $3' \\
        sh \"$root\" \"$triple\" \"$release_flag\"
}
set --
for triple in $triples; do
    if [ -n \"${LINTERNA_MODEL_STAGE:-}\" ] && [ -n \"${RUSTFLAGS:-}\" ]; then
        run_cargo \"LINTERNA_MODEL_STAGE=$LINTERNA_MODEL_STAGE\" \"RUSTFLAGS=$RUSTFLAGS\"
    elif [ -n \"${LINTERNA_MODEL_STAGE:-}\" ]; then
        run_cargo \"LINTERNA_MODEL_STAGE=$LINTERNA_MODEL_STAGE\"
    else
        run_cargo
    fi
    set -- \"$@\" \"$root/target/$triple/$profile/{PACKAGE}\"
done

mkdir -p \"$TARGET_BUILD_DIR/$EXECUTABLE_FOLDER_PATH\"
lipo -create \"$@\" -output \"$TARGET_BUILD_DIR/$EXECUTABLE_PATH\"
{VIDEOS}";

const BASE_XCCONFIG: &str = "// Build settings for {DISPLAY}, written by `cargo xtask release`. No team is kept in the repository: copy
// Local.xcconfig.example to Local.xcconfig (which git ignores) and put yours there.
DEVELOPMENT_TEAM =
#include? \"Local.xcconfig\"
";

const LOCAL_XCCONFIG_EXAMPLE: &str =
    "// Copy to Local.xcconfig, which git ignores, and set your Apple developer team id.
DEVELOPMENT_TEAM = YOUR_TEAM_ID
";

/// What a sandboxed game may do: the network, for online play and cloud saves, and game controllers.
const ENTITLEMENTS: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>
<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">
<plist version=\"1.0\">
<dict>
    <key>com.apple.security.app-sandbox</key>
    <true/>
    <key>com.apple.security.network.client</key>
    <true/>
    <key>com.apple.security.device.usb</key>
    <true/>
    <key>com.apple.security.device.bluetooth</key>
    <true/>
</dict>
</plist>
";

/// Writes the project for `game` into `dir`, everything but what XcodeGen makes from it. The entitlements are written
/// once and then the game's own. `sells` adds the App Store to the project, and `game_center` Game Center.
pub fn write(
    game: &GameInfo,
    release: &Release,
    dir: &Path,
    sells: bool,
    game_center: Option<&GameCenter>,
) -> Result<()> {
    let (sources, assets) = if dir.join("Assets.xcassets").is_dir() {
        (
            "    sources:\n      - path: Assets.xcassets\n",
            "        ASSETCATALOG_COMPILER_APPICON_NAME: AppIcon\n",
        )
    } else {
        ("", "")
    };
    let inside = dir
        .strip_prefix(&game.root)
        .context("the project must be inside the repository")?;
    let up = vec![".."; inside.components().count()].join("/");
    let identifier = ios_bundle_identifier(&game.package);
    let store = StoreParts::new(
        sells || game_center.is_some(),
        dir,
        "macOS",
        "13.0",
        &identifier,
    );
    let friends = game_center.map_or(String::new(), GameCenter::plist_line);
    let fill = |template: &str| {
        template
            .replace("{DEPENDENCIES}", &store.dependencies)
            .replace("{SCHEME}", &store.scheme)
            .replace("{STORE_TARGET}", &store.target)
            .replace("{SOURCES}", sources)
            .replace("{ASSET_SETTINGS}", assets)
            .replace("{NAME}", &game.name())
            .replace("{DISPLAY}", &game.display_name)
            .replace("{PACKAGE}", &game.package)
            .replace("{ID}", &identifier)
            .replace("{VERSION}", &release.version)
            .replace("{BUILD}", &release.build.to_string())
            .replace("{TARGETS}", &TARGETS.join(" "))
            .replace("{ROOT}", &up)
    };
    let config = dir.join("Config");
    fs::create_dir_all(&config)?;
    // Filled last, so nothing in the text is taken for a placeholder.
    let yml = fill(PROJECT_YML).replace("{FRIENDS}", &friends);
    fs::write(dir.join("project.yml"), yml)?;
    apple_store::write_source(dir, sells)?;
    apple_social::write_source(dir, game_center)?;
    let script = dir.join("build-rust.sh");
    let videos = game.dir.join("videos");
    let clips = devtools::assets::video_files_in(&game.dir)?
        .iter()
        .map(|clip| Ok(clip.strip_prefix(&videos)?.to_string_lossy().into_owned()))
        .collect::<Result<Vec<_>>>()?;
    let copy = match clips.is_empty() {
        true => String::new(),
        false => {
            // cargo reports the package's folder with links resolved, which `root` may not be.
            let from = fs::canonicalize(&videos)?;
            let from = from.strip_prefix(fs::canonicalize(&game.root)?)?;
            devtools::assets::video_copy_script(
                &from.to_string_lossy(),
                &clips,
                "UNLOCALIZED_RESOURCES_FOLDER_PATH",
            )
        }
    };
    // Filled last, so nothing in a clip's name is taken for a placeholder.
    fs::write(&script, fill(BUILD_SCRIPT).replace("{VIDEOS}", &copy))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755))?;
    }
    fs::write(config.join("Base.xcconfig"), fill(BASE_XCCONFIG))?;
    fs::write(
        config.join("Local.xcconfig.example"),
        LOCAL_XCCONFIG_EXAMPLE,
    )?;
    let entitlements = config.join(format!("{}.entitlements", game.name()));
    if game_center.is_some() {
        // Apple asks a sandboxed game with Game Center to allow connections both ways.
        let keys = [
            "com.apple.security.network.server",
            apple_social::ENTITLEMENT,
        ];
        apple_social::write_entitlements(&entitlements, ENTITLEMENTS, &keys)?;
    } else if !entitlements.exists() {
        fs::write(entitlements, ENTITLEMENTS)?;
    }
    Ok(())
}
