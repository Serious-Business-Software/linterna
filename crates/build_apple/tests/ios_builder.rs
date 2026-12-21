//! The iOS builder: it conforms, names what a machine lacks, archives and exports with the game's own version, and
//! leaves the team id where the owner put it. Xcode is a stand-in here that records what it was told.
#![cfg(unix)]

use build_apple::{Ios, Tools};
use builders::{Builder, GameInfo, Signing, conformance};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

fn game() -> GameInfo {
    static CALLS: AtomicU32 = AtomicU32::new(0);
    let n = CALLS.fetch_add(1, Ordering::SeqCst);
    let dir: PathBuf = std::env::temp_dir().join(format!("build-ios-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    conformance::sample_game(&dir).unwrap()
}

/// Stands in for `xcodebuild`: logs each call, makes the archive or the exported app, and keeps the export options.
const XCODEBUILD: &str = r#"#!/bin/sh
here=$(dirname "$0")
echo "$@" >> "$here/calls.txt"
while [ $# -gt 0 ]; do
    case "$1" in
        -archivePath) archive=$2 ;;
        -exportPath) export=$2 ;;
        -exportOptionsPlist) cp "$2" "$here/options.plist" ;;
    esac
    shift
done
if [ -n "${export:-}" ]; then
    [ -d "$archive" ] || exit 1
    mkdir -p "$export" && echo app > "$export/CoinRush.ipa"
else
    mkdir -p "$archive"
fi
"#;

fn script(dir: &Path, name: &str, text: &str) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, text).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

/// The builder on a pretend Mac whose Xcode lives in `<game>/target/tools`.
fn on_a_mac(game: &GameInfo) -> Ios {
    let dir = game.root.join("target/tools");
    Ios::with_tools(Tools {
        mac: true,
        xcodebuild: script(&dir, "xcodebuild", XCODEBUILD),
        xcodegen: script(&dir, "xcodegen", "#!/bin/sh\nexit 0\n"),
        ..Tools::default()
    })
}

fn tool_file(game: &GameInfo, name: &str) -> String {
    std::fs::read_to_string(game.root.join("target/tools").join(name)).unwrap()
}

fn set_up_signing(game: &GameInfo, team: &str) {
    let project = game.root.join("ios/CoinRush");
    std::fs::create_dir_all(project.join("Config")).unwrap();
    std::fs::create_dir_all(project.join("Assets.xcassets/AppIcon.appiconset")).unwrap();
    std::fs::write(
        project.join("Config/Local.xcconfig"),
        format!("// mine\nDEVELOPMENT_TEAM = {team}\n"),
    )
    .unwrap();
}

#[test]
fn the_ios_builder_conforms() {
    let game = game();
    conformance::check(&on_a_mac(&game), &game).unwrap();
    let _ = std::fs::remove_dir_all(&game.root);
}

#[test]
fn away_from_a_mac_the_one_need_is_a_mac() {
    let game = game();
    let tools = Tools {
        mac: false,
        ..Tools::default()
    };
    let needs = Ios::with_tools(tools).needs(&game, &game.release(true).unwrap());
    assert_eq!(needs.len(), 1, "{needs:?}");
    assert!(needs[0].what.contains("Mac") && needs[0].fix.contains("--platform"));
    let _ = std::fs::remove_dir_all(&game.root);
}

#[test]
fn a_signed_release_needs_a_team_and_an_icon() {
    let game = game();
    let asks = |signed: bool, what: &str| {
        let needs = on_a_mac(&game).needs(&game, &game.release(signed).unwrap());
        needs.iter().any(|n| n.what.contains(what))
    };
    assert!(asks(true, "team") && asks(true, "icon"));
    assert!(!asks(false, "team") && !asks(false, "icon"));
    set_up_signing(&game, "YOUR_TEAM_ID");
    assert!(asks(true, "team"), "the example's value is not a team");
    set_up_signing(&game, "ABCDE12345");
    assert!(!asks(true, "team") && !asks(true, "icon"));
    let _ = std::fs::remove_dir_all(&game.root);
}

#[test]
fn a_signed_release_is_archived_and_exported_with_the_games_own_build_number() {
    let game = game();
    set_up_signing(&game, "ABCDE12345");
    let release = game.release(true).unwrap();
    let ios = on_a_mac(&game);
    ios.prepare(&game, &release).unwrap();
    let out = game.root.join("out");
    std::fs::create_dir_all(&out).unwrap();
    let made = ios.build(&game, &release, &out).unwrap();
    assert_eq!(made.len(), 1);
    assert_eq!(made[0].path, PathBuf::from("CoinRush-1.0.0-1.ipa"));
    assert_eq!(made[0].signing, Signing::Signed);
    let left: Vec<_> = std::fs::read_dir(&out).unwrap().collect();
    assert_eq!(left.len(), 1, "work files are left behind: {left:?}");

    let calls = tool_file(&game, "calls.txt");
    let calls: Vec<&str> = calls.lines().collect();
    assert_eq!(calls.len(), 2, "{calls:?}");
    assert!(calls[0].contains("-scheme CoinRush -configuration Release"));
    assert!(calls[0].contains("generic/platform=iOS"));
    assert!(calls[0].ends_with("-allowProvisioningUpdates archive"));
    assert!(calls[1].starts_with("-exportArchive "));
    let options = tool_file(&game, "options.plist");
    for part in [
        "<key>method</key>\n    <string>app-store-connect</string>",
        "<key>destination</key>\n    <string>export</string>",
        "<key>teamID</key>\n    <string>ABCDE12345</string>",
        "<key>manageAppVersionAndBuildNumber</key>\n    <false/>",
    ] {
        assert!(options.contains(part), "{part}\n{options}");
    }
    let yml = std::fs::read_to_string(game.root.join("ios/CoinRush/project.yml")).unwrap();
    assert!(!yml.contains("ABCDE12345"), "the team id reached git");
    let ignored = std::fs::read_to_string(game.root.join("ios/CoinRush/.gitignore")).unwrap();
    assert!(ignored.lines().any(|l| l == "Config/Local.xcconfig"));
    let _ = std::fs::remove_dir_all(&game.root);
}

#[test]
fn an_unsigned_release_stops_at_an_unsigned_archive() {
    let game = game();
    let release = game.release(false).unwrap();
    let out = game.root.join("out");
    std::fs::create_dir_all(&out).unwrap();
    let ios = on_a_mac(&game);
    ios.prepare(&game, &release).unwrap();
    let made = ios.build(&game, &release, &out).unwrap();
    assert_eq!(made[0].path, PathBuf::from("CoinRush-1.0.0-1.xcarchive"));
    assert_eq!(made[0].signing, Signing::Unsigned);
    let calls = tool_file(&game, "calls.txt");
    assert!(calls.contains("CODE_SIGNING_ALLOWED=NO") && !calls.contains("-exportArchive"));
    let _ = std::fs::remove_dir_all(&game.root);
}
