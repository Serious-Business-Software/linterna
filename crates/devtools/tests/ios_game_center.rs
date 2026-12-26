//! A game whose manifest lists the `social` service gets Game Center in its Xcode project (GS-15): the Swift class and
//! Apple's ids in the services framework, the entitlement, and the text about friends. Other games' projects are
//! unchanged, and a game may have the store, Game Center, both or neither.

use devtools::apple_social::{ENTITLEMENT, GameCenter};
use devtools::ios_xcode::{XcodeProject, write_spec};
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

fn repo(metadata: &str) -> PathBuf {
    static CALLS: AtomicU32 = AtomicU32::new(0);
    let n = CALLS.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("ios-game-center-{}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(dir.join("src/main.rs"), "fn main() {}\n").unwrap();
    set(&dir, metadata);
    dir
}

fn set(root: &Path, metadata: &str) {
    let manifest = format!(
        "[package]\nname = \"chart\"\nversion = \"1.0.0\"\nedition = \"2024\"\n[package.metadata.linterna]\n{metadata}\n[workspace]\n"
    );
    fs::write(root.join("Cargo.toml"), manifest).unwrap();
}

/// The files of the services framework, sorted.
fn sources(dir: &Path) -> Vec<String> {
    let mut names: Vec<_> = fs::read_dir(dir.join("LinternaServices"))
        .map(|files| files.map(|f| f.unwrap().file_name().into_string().unwrap()))
        .into_iter()
        .flatten()
        .collect();
    names.sort();
    names
}

#[test]
fn a_game_with_leaderboards_gets_the_class_the_ids_and_the_entitlement() {
    let root = repo(
        "services = [\"social\"]\n[package.metadata.linterna.game_center]\nfriends = \"Shows how {NAME} did.\"\n\
         achievements = { first_win = \"com.example.chart.first_win\" }\n",
    );
    let (dir, _) = write_spec(&root, "chart", None).unwrap();
    let yml = fs::read_to_string(dir.join("project.yml")).unwrap();
    assert!(
        yml.contains("      - target: LinternaServices\n        embed: true\n"),
        "{yml}"
    );
    assert!(yml.contains("        CODE_SIGN_ENTITLEMENTS: Config/Chart.entitlements\n"));
    assert!(yml.contains("        NSGKFriendListUsageDescription: \"Shows how {NAME} did.\"\n"));
    assert_eq!(
        sources(&dir),
        ["LinternaGameCenter.swift", "LinternaGameCenterIds.swift"]
    );
    let ids = dir.join("LinternaServices/LinternaGameCenterIds.swift");
    let ids = fs::read_to_string(ids).unwrap();
    assert!(
        ids.contains("    \"first_win\": \"com.example.chart.first_win\",\n"),
        "{ids}"
    );
    assert!(
        ids.contains("let linternaBoardIds: [String: String] = [\n    :\n]\n"),
        "{ids}"
    );
    let rights = fs::read_to_string(dir.join("Config/Chart.entitlements")).unwrap();
    assert!(
        rights.contains(&format!("<key>{ENTITLEMENT}</key>\n    <true/>\n</dict>")),
        "{rights}"
    );
}

#[test]
fn each_service_brings_only_its_own_source_and_takes_it_away_again() {
    let root = repo("services = [\"store\", \"social\"]");
    let (dir, _) = write_spec(&root, "chart", None).unwrap();
    assert_eq!(sources(&dir).len(), 3);
    set(&root, "services = [\"store\"]");
    write_spec(&root, "chart", None).unwrap();
    assert_eq!(sources(&dir), ["LinternaServices.swift"]);
    set(&root, "services = [\"social\"]");
    write_spec(&root, "chart", None).unwrap();
    assert_eq!(sources(&dir).len(), 2);
    assert!(!sources(&dir).contains(&"LinternaServices.swift".to_string()));
}

#[test]
fn a_game_that_asks_for_everything_gets_every_key_once() {
    let root = repo(
        "services = [\"store\", \"social\"]\nmotion = \"Tilt.\"\ncamera = \"Look.\"\nframe-rate = \"fastest\"\n\
         [package.metadata.linterna.game_center]\nfriends = \"Friends.\"\n",
    );
    let (dir, _) = write_spec(&root, "chart", None).unwrap();
    let yml = fs::read_to_string(dir.join("project.yml")).unwrap();
    let keys = "          - UIInterfaceOrientationPortrait
          - UIInterfaceOrientationPortraitUpsideDown
          - UIInterfaceOrientationLandscapeLeft
          - UIInterfaceOrientationLandscapeRight
        CADisableMinimumFrameDurationOnPhone: true
        NSMotionUsageDescription: \"Tilt.\"
        NSCameraUsageDescription: \"Look.\"
        NSGKFriendListUsageDescription: \"Friends.\"
    settings:
";
    assert!(yml.contains(keys), "{yml}");
    for once in [
        "UIApplicationSupportsMultipleScenes: false\n",
        "CODE_SIGN_ENTITLEMENTS: ",
        "      - target: LinternaServices\n",
    ] {
        assert_eq!(yml.matches(once).count(), 1, "{once} in {yml}");
    }
    assert!(!yml.contains("UIRequiresFullScreen"));
    let unfilled = |l: &str| l.replace("{}", "").contains('{');
    assert!(!yml.lines().any(unfilled), "{yml}");
    assert_eq!(sources(&dir).len(), 3);
}

#[test]
fn a_game_without_it_has_the_project_it_always_had() {
    let root = repo("services = []");
    let (dir, _) = write_spec(&root, "chart", None).unwrap();
    let yml = fs::read_to_string(dir.join("project.yml")).unwrap();
    let before = XcodeProject::new("chart", "../..")
        .with_version(&devtools::ios::IosVersion::of_package(&root, "chart").unwrap())
        .project_yml();
    assert_eq!(yml, before);
    for absent in ["ENTITLEMENTS", "{", "NSGK", "LinternaServices"] {
        let absent_from_yml = yml.lines().all(|l| l.contains("{}") || !l.contains(absent));
        assert!(absent_from_yml, "{absent} in {yml}");
    }
    assert!(!dir.join("Config/Chart.entitlements").exists());
    assert!(!dir.join("LinternaServices").exists());
}

#[test]
fn entitlements_the_game_wrote_are_kept_and_checked() {
    let root = repo("services = [\"social\"]");
    let file = root.join("ios/Chart/Config/Chart.entitlements");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, "<plist><dict></dict></plist>").unwrap();
    let error = write_spec(&root, "chart", None).unwrap_err().to_string();
    assert!(error.contains(ENTITLEMENT), "{error}");
    let own = format!(
        "<plist><dict><key>{ENTITLEMENT}</key><true/><key>mine</key><true/></dict></plist>"
    );
    fs::write(&file, &own).unwrap();
    write_spec(&root, "chart", None).unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), own);
}

#[test]
fn nobody_is_said_to_be_signed_out_before_apple_has_answered() {
    let root = repo("services = [\"social\"]");
    let (dir, _) = write_spec(&root, "chart", None).unwrap();
    let source = dir.join("LinternaServices/LinternaGameCenter.swift");
    let source = fs::read_to_string(source).unwrap();
    // The one place that says it, whoever asked for it to be said.
    assert_eq!(source.matches("signed_out").count(), 1);
    let say = &source[source.find("private func sayPlayer() {").unwrap()..];
    let first = say.lines().nth(1).unwrap().trim();
    assert_eq!(
        first,
        "guard answered || player.isAuthenticated else { return }"
    );
    assert!(say.find("signed_out").unwrap() < say.find("private func signIn").unwrap());
    let set: Vec<_> = source
        .lines()
        .filter(|l| l.contains("answered ="))
        .collect();
    let heard = &source[source.find("private func heard(").unwrap()..];
    assert_eq!(
        set.len(),
        2,
        "false at first, and true in Apple's handler: {set:?}"
    );
    assert_eq!(heard.lines().nth(1).unwrap().trim(), "answered = true");
}

#[test]
fn a_mistake_in_the_table_names_its_key() {
    let read = |game_center: serde_json::Value| {
        let settings = json!({"services": ["social"], "game_center": game_center});
        GameCenter::of(|key| settings.get(key))
    };
    for (table, named) in [
        (json!({"freinds": "Why."}), "freinds"),
        (json!({"friends": " "}), "game_center.friends"),
        (json!({"achievements": {"win": 3}}), "achievements.win"),
        (
            json!({"leaderboards": {"points": "a\"b"}}),
            "leaderboards.points",
        ),
        (
            json!({"leaderboards": ["points"]}),
            "game_center.leaderboards",
        ),
    ] {
        let error = read(table).unwrap_err().to_string();
        assert!(error.contains(named), "{error}");
    }
    assert_eq!(read(json!({})).unwrap(), Some(GameCenter::default()));
    let settings = json!({"services": ["store"], "game_center": {}});
    assert_eq!(GameCenter::of(|key| settings.get(key)).unwrap(), None);
}
