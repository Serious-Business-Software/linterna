//! The Mac builder: a generated project of its own, for both kinds of Mac chip at the game's version, released to the
//! Mac App Store or as a direct download. Xcode is a stand-in here that records what it was told.
#![cfg(unix)]

use build_apple::{Mac, Tools};
use builders::{Builder, GameInfo, Signing, conformance};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

fn game(settings: &str) -> GameInfo {
    static CALLS: AtomicU32 = AtomicU32::new(0);
    let n = CALLS.fetch_add(1, Ordering::SeqCst);
    let dir: PathBuf = std::env::temp_dir().join(format!("build-mac-{}-{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let game = conformance::sample_game(&dir).unwrap();
    let manifest = game.dir.join("Cargo.toml");
    let mut text = std::fs::read_to_string(&manifest).unwrap();
    text += "\n[package.metadata.linterna]\nios_build = 4\nandroid_version_code = 4\n";
    text += settings;
    std::fs::write(&manifest, text).unwrap();
    GameInfo::load(&dir, "coin_rush").unwrap()
}

/// Stands in for `xcodebuild`: makes the archive, or exports a package or an app by the method asked for.
const XCODEBUILD: &str = r#"#!/bin/sh
here=$(dirname "$0")
echo "$@" >> "$here/calls.txt"
while [ $# -gt 0 ]; do
    case "$1" in
        -archivePath) archive=$2 ;;
        -exportPath) export=$2 ;;
        -exportOptionsPlist) options=$2 ;;
    esac
    shift
done
mkdir -p "$archive"
[ -n "${export:-}" ] || exit 0
mkdir -p "$export"
if grep -q developer-id "$options"; then
    mkdir -p "$export/CoinRush.app/Contents"
else
    echo pkg > "$export/CoinRush.pkg"
fi
"#;

/// Stands in for `ditto -c -k --keepParent <app> <zip>`.
const DITTO: &str =
    "#!/bin/sh\n[ \"$1 $2 $3\" = \"-c -k --keepParent\" ] && [ -d \"$4\" ] && echo zip > \"$5\"\n";

fn script(dir: &Path, name: &str, text: &str) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, text).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

fn on_a_mac(game: &GameInfo) -> Mac {
    let dir = game.root.join("target/tools");
    Mac::with_tools(Tools {
        mac: true,
        xcodebuild: script(&dir, "xcodebuild", XCODEBUILD),
        xcodegen: script(&dir, "xcodegen", "#!/bin/sh\nexit 0\n"),
        ditto: script(&dir, "ditto", DITTO),
    })
}

fn read(game: &GameInfo, file: &str) -> String {
    std::fs::read_to_string(game.root.join("mac/CoinRush").join(file)).unwrap()
}

/// Releases the game signed, with a team set, and returns the file's name and its signing.
fn released(game: &GameInfo) -> (String, Signing) {
    let release = game.release(true).unwrap();
    let mac = on_a_mac(game);
    mac.prepare(game, &release).unwrap();
    let local = game.root.join("mac/CoinRush/Config/Local.xcconfig");
    std::fs::write(local, "DEVELOPMENT_TEAM = ABCDE12345\n").unwrap();
    let out = game.root.join("out");
    std::fs::create_dir_all(&out).unwrap();
    let made = mac.build(game, &release, &out).unwrap();
    assert_eq!(made.len(), 1);
    assert!(out.join(&made[0].path).is_file(), "{made:?}");
    (made[0].path.display().to_string(), made[0].signing)
}

#[test]
fn the_mac_builder_conforms() {
    let game = game("");
    conformance::check(&on_a_mac(&game), &game).unwrap();
    let _ = std::fs::remove_dir_all(&game.root);
}

#[test]
fn the_project_carries_the_version_and_holds_no_team() {
    let game = game("");
    let mac = on_a_mac(&game);
    mac.prepare(&game, &game.release(true).unwrap()).unwrap();
    let yml = read(&game, "project.yml");
    for line in [
        "name: CoinRush",
        "    platform: macOS",
        "        CFBundleDisplayName: Coin Rush",
        "        PRODUCT_BUNDLE_IDENTIFIER: dev.seriousbusiness.CoinRush",
        "        MARKETING_VERSION: \"1.0.0\"",
        "        CURRENT_PROJECT_VERSION: \"4\"",
        "        CODE_SIGN_ENTITLEMENTS: Config/CoinRush.entitlements",
        "        ENABLE_HARDENED_RUNTIME: YES",
    ] {
        assert!(yml.lines().any(|l| l == line), "missing {line:?} in\n{yml}");
    }
    assert!(!yml.contains("Assets.xcassets") && !yml.contains("DEVELOPMENT_TEAM"));
    assert!(read(&game, "Config/Base.xcconfig").contains("#include? \"Local.xcconfig\""));
    assert!(read(&game, ".gitignore").contains("Config/Local.xcconfig"));
    let script = read(&game, "build-rust.sh");
    assert!(script.contains("aarch64-apple-darwin x86_64-apple-darwin"));
    assert!(script.contains("root=$(cd \"$SRCROOT/../..\" && pwd)"));
    assert!(!script.contains('{') || !script.contains("{PACKAGE}"));
    let _ = std::fs::remove_dir_all(&game.root);
}

#[test]
fn the_entitlements_belong_to_the_game_once_they_are_written() {
    let game = game("");
    let mac = on_a_mac(&game);
    let release = game.release(true).unwrap();
    mac.prepare(&game, &release).unwrap();
    let file = "Config/CoinRush.entitlements";
    assert!(read(&game, file).contains("com.apple.security.app-sandbox"));
    std::fs::write(game.root.join("mac/CoinRush").join(file), "mine").unwrap();
    mac.prepare(&game, &release).unwrap();
    assert_eq!(read(&game, file), "mine");
    let _ = std::fs::remove_dir_all(&game.root);
}

#[test]
fn the_mac_app_store_gets_a_package_and_a_direct_download_a_zip() {
    let store = game("");
    assert_eq!(
        released(&store),
        ("CoinRush-1.0.0-4.pkg".to_string(), Signing::Signed)
    );
    let _ = std::fs::remove_dir_all(&store.root);
    let direct = game("mac_distribution = \"direct\"\n");
    assert_eq!(
        released(&direct),
        ("CoinRush-1.0.0-4.zip".to_string(), Signing::Signed)
    );
    let _ = std::fs::remove_dir_all(&direct.root);
}

#[test]
fn only_the_store_needs_an_icon_and_another_distribution_is_refused() {
    let asks = |game: &GameInfo, what: &str| {
        let needs = on_a_mac(game).needs(game, &game.release(true).unwrap());
        needs.iter().any(|n| n.what.contains(what))
    };
    let (store, direct) = (game(""), game("mac_distribution = \"direct\"\n"));
    assert!(asks(&store, "icon") && !asks(&direct, "icon"));
    let odd = game("mac_distribution = \"floppy\"\n");
    assert!(asks(&odd, "mac_distribution"));
    let e = on_a_mac(&odd).prepare(&odd, &odd.release(true).unwrap());
    assert!(e.unwrap_err().to_string().contains("mac_distribution"));
    for game in [store, direct, odd] {
        let _ = std::fs::remove_dir_all(&game.root);
    }
}
