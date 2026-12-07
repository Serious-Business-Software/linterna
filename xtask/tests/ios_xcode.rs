//! `cargo xtask ios <package> --xcode` writes the XcodeGen spec and the cargo build script for any game (F-162).
//! Wickwood's committed project is this output, so nothing in it is a hand edit the generator would lose.

use std::path::Path;
use xtask::ios_xcode::XcodeProject;

fn repo() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap()
}

#[test]
fn wickwood_project_is_the_generator_output() {
    let project = XcodeProject::new("wickwood", "../..");
    let committed =
        |file: &str| std::fs::read_to_string(repo().join("ios/Wickwood").join(file)).unwrap();
    assert_eq!(project.project_yml(), committed("project.yml"));
    assert_eq!(project.build_script(), committed("build-rust.sh"));
    assert_eq!(project.name(), "Wickwood");
}

#[test]
fn any_game_gets_its_own_names_and_paths() {
    let project = XcodeProject::new("coin_rush", "../../..");
    assert_eq!(project.name(), "CoinRush");
    let yml = project.project_yml();
    for line in [
        "name: CoinRush",
        "  CoinRush:",
        "        CFBundleDisplayName: Coin Rush",
        "        PRODUCT_BUNDLE_IDENTIFIER: dev.seriousbusiness.CoinRush",
        "    DEVELOPMENT_TEAM: $(DEVELOPMENT_TEAM)",
        &format!(
            "        MARKETING_VERSION: \"{}\"",
            env!("CARGO_PKG_VERSION")
        ),
        "                UISceneDelegateClassName: LinternaSceneDelegate",
        "        ENABLE_USER_SCRIPT_SANDBOXING: NO",
    ] {
        assert!(yml.lines().any(|l| l == line), "missing {line:?} in\n{yml}");
    }
    let script = project.build_script();
    assert!(script.contains("root=$(cd \"$SRCROOT/../../..\" && pwd)"));
    assert!(script.contains("cargo build --locked -p coin_rush --bin coin_rush"));
    assert!(script.contains("cp \"$root/target/$triple/$profile/coin_rush\""));
    assert!(!script.contains("wickwood") && !yml.contains("Wickwood"));
}
