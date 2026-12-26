//! A fixture game's Xcode project (F-162, Q3-1, M-32), from `devtools::ios_xcode`, written into a throwaway
//! repository: the orientation and version come from the package, the spec signs through `Config/Base.xcconfig`
//! with no team in any written file, the untracked `Local.xcconfig` is where a team goes, and the build script runs
//! cargo from the repository root with the SSH agent passed through for git dependencies.

use devtools::ios::{IosVersion, Orientation};
use devtools::ios_xcode::{XcodeProject, write_spec};
use std::path::{Path, PathBuf};

/// A throwaway workspace with one game package, `tg_game`, upright at version 1.4.0 and build 7.
fn repo(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("xtask-ios-fixture-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("crates/tg_game/src")).unwrap();
    std::fs::write(dir.join("crates/tg_game/src/main.rs"), "fn main() {}\n").unwrap();
    std::fs::write(
        dir.join("crates/tg_game/Cargo.toml"),
        "[package]\nname = \"tg_game\"\nversion = \"1.4.0\"\nedition = \"2021\"\n\n\
         [package.metadata.linterna]\norientation = \"portrait\"\nios_build = 7\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("Cargo.toml"),
        "[workspace]\nmembers = [\"crates/*\"]\nresolver = \"2\"\n",
    )
    .unwrap();
    dir
}

fn read(dir: &Path, file: &str) -> String {
    std::fs::read_to_string(dir.join(file)).unwrap_or_else(|e| panic!("{file}: {e}"))
}

#[test]
fn the_orientation_and_version_come_from_the_package() {
    let root = repo("package");
    assert_eq!(
        Orientation::of_package(&root, "tg_game").unwrap(),
        Orientation::Portrait
    );
    assert_eq!(
        IosVersion::of_package(&root, "tg_game").unwrap(),
        IosVersion {
            marketing: "1.4.0".into(),
            build: 7
        }
    );
    assert!(Orientation::of_package(&root, "missing").is_err());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_metadata_is_checked() {
    let metadata = serde_json::json!({
        "packages": [
            {"name": "plain", "version": "0.4.0", "metadata": null},
            {"name": "sloped", "version": "1.0.0", "metadata": {"linterna": {"orientation": "diagonal"}}},
            {"name": "zero", "version": "1.0.0", "metadata": {"linterna": {"ios_build": 0}}},
        ]
    });
    assert_eq!(
        Orientation::from_metadata(&metadata, "plain").unwrap(),
        Orientation::Landscape
    );
    assert_eq!(
        IosVersion::from_metadata(&metadata, "plain").unwrap().build,
        1
    );
    let bad = Orientation::from_metadata(&metadata, "sloped")
        .unwrap_err()
        .to_string();
    assert!(bad.contains("\"landscape\" or \"portrait\""), "{bad}");
    let bad = IosVersion::from_metadata(&metadata, "zero")
        .unwrap_err()
        .to_string();
    assert!(bad.contains("ios_build"), "{bad}");
}

#[test]
fn the_written_project_signs_through_an_xcconfig_with_no_team() {
    let root = repo("spec");
    let (dir, name) = write_spec(&root, "tg_game", None).unwrap();
    assert_eq!(name, "TgGame");
    assert_eq!(dir, root.join("ios/TgGame"));
    let yml = read(&dir, "project.yml");
    for line in [
        "name: TgGame",
        "configFiles:",
        "  Debug: Config/Base.xcconfig",
        "  Release: Config/Base.xcconfig",
        "        CFBundleDisplayName: Tg Game",
        "        PRODUCT_BUNDLE_IDENTIFIER: dev.seriousbusiness.TgGame",
        "        MARKETING_VERSION: \"1.4.0\"",
        "        CURRENT_PROJECT_VERSION: \"7\"",
        "          - UIInterfaceOrientationPortrait",
        "                UISceneDelegateClassName: LinternaSceneDelegate",
        "        outputFiles:",
        "          - \"$(TARGET_BUILD_DIR)/$(EXECUTABLE_PATH)\"",
    ] {
        assert!(yml.lines().any(|l| l == line), "missing {line:?} in\n{yml}");
    }
    // Upright on a phone, and every way up on a tablet, whose window can have any shape.
    let (phone, tablet) = yml
        .split_once("        UISupportedInterfaceOrientations~ipad:")
        .expect("both lists");
    assert!(!phone.contains("Landscape"));
    assert_eq!(tablet.matches("- UIInterfaceOrientation").count(), 4);
    assert!(!yml.contains("UIRequiresFullScreen"));
    assert!(!yml.contains("DEVELOPMENT_TEAM"), "{yml}");
    let base = read(&dir, "Config/Base.xcconfig");
    let lines: Vec<&str> = base.lines().filter(|l| !l.starts_with("//")).collect();
    assert_eq!(
        lines,
        ["DEVELOPMENT_TEAM =", "#include? \"Local.xcconfig\""]
    );
    let example = read(&dir, "Config/Local.xcconfig.example");
    assert!(
        example
            .lines()
            .any(|l| l == "DEVELOPMENT_TEAM = YOUR_TEAM_ID"),
        "{example}"
    );
    assert!(!dir.join("Config/Local.xcconfig").exists());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_build_script_runs_cargo_at_the_root_with_the_ssh_agent() {
    let root = repo("script");
    let (dir, _) = write_spec(&root, "tg_game", Some(Path::new("apple/TgGame"))).unwrap();
    let script = read(&dir, "build-rust.sh");
    assert!(
        script.contains("root=$(cd \"$SRCROOT/../..\" && pwd)"),
        "{script}"
    );
    assert!(script.contains("cargo build --locked -p tg_game --bin tg_game"));
    assert!(
        script.contains("SSH_AUTH_SOCK=\"${SSH_AUTH_SOCK:-}\""),
        "{script}"
    );
    assert!(script.contains("cp \"$root/target/$triple/$profile/tg_game\""));
    assert!(
        write_spec(&root, "tg_game", Some(Path::new("."))).is_err(),
        "not the root"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn any_game_gets_its_own_names() {
    let project = XcodeProject::new("coin_rush", "../../..");
    assert_eq!(project.name(), "CoinRush");
    let yml = project.project_yml();
    assert!(yml.lines().any(|l| l == "  CoinRush:"), "{yml}");
    assert!(
        project
            .build_script()
            .contains("-p coin_rush --bin coin_rush")
    );
    assert!(
        project
            .base_xcconfig()
            .contains("cargo xtask ios coin_rush --xcode")
    );
    assert!(!project.base_xcconfig().contains("Garland") && !yml.contains("Wickwood"));
}
