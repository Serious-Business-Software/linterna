//! The text iOS shows when a game asks for the motion sensors: `motion` in the game's manifest becomes
//! `NSMotionUsageDescription` in the app bundle and in the Xcode project, and a game without it gets neither.

use devtools::ios::{IosPlist, Orientation, motion_text};
use devtools::ios_xcode::{XcodeProject, write_spec};
use std::sync::atomic::{AtomicU32, Ordering};

const PLIST: IosPlist<'static> = IosPlist {
    name: "Tilt",
    identifier: "dev.example.tilt",
    executable: "tilt",
    version: "1.0.0",
};

#[test]
fn the_text_comes_from_the_manifest_and_must_say_something() {
    let metadata = serde_json::json!({"packages": [
        {"name": "still", "metadata": null},
        {"name": "tilt", "metadata": {"linterna": {"motion": "Tilt to steer."}}},
        {"name": "blank", "metadata": {"linterna": {"motion": "  "}}},
        {"name": "yes", "metadata": {"linterna": {"motion": true}}},
    ]});
    assert_eq!(motion_text(&metadata, "still").unwrap(), None);
    assert_eq!(
        motion_text(&metadata, "tilt").unwrap().as_deref(),
        Some("Tilt to steer.")
    );
    for bad in ["blank", "yes"] {
        let error = motion_text(&metadata, bad).unwrap_err().to_string();
        assert!(
            error.contains("package.metadata.linterna.motion"),
            "{error}"
        );
    }
}

#[test]
fn the_app_bundle_carries_the_text() {
    let with = PLIST.to_xml_with(Orientation::Portrait, Some("Tilt & turn"));
    assert!(
        with.contains(
            "    <key>NSMotionUsageDescription</key>\n    <string>Tilt &amp; turn</string>\n"
        ),
        "{with}"
    );
    assert_eq!(
        PLIST.to_xml_with(Orientation::Portrait, None),
        PLIST.to_xml_in(Orientation::Portrait)
    );
}

#[test]
fn the_xcode_project_carries_the_text_and_is_unchanged_without_it() {
    let plain = XcodeProject::new("tilt", "../..").project_yml();
    assert!(!plain.contains("NSMotion") && !plain.contains("{MOTION}"));
    let text = "Steer: \"tilt\" {NAME} # both ways";
    let with = XcodeProject::new("tilt", "../..")
        .with_motion(Some(text.into()))
        .project_yml();
    let line = "        NSMotionUsageDescription: \"Steer: \\\"tilt\\\" {NAME} # both ways\"\n";
    assert!(with.contains(line), "{with}");
    assert_eq!(with.replace(line, ""), plain);
}

#[test]
fn a_games_project_takes_the_text_from_its_manifest() {
    static CALLS: AtomicU32 = AtomicU32::new(0);
    let n = CALLS.fetch_add(1, Ordering::SeqCst);
    let root = std::env::temp_dir().join(format!("ios-motion-{}-{n}", std::process::id()));
    let game = root.join("crates/tilt");
    std::fs::create_dir_all(game.join("src")).unwrap();
    std::fs::write(game.join("src/main.rs"), "fn main() {}\n").unwrap();
    std::fs::write(
        game.join("Cargo.toml"),
        "[package]\nname = \"tilt\"\nversion = \"1.0.0\"\nedition = \"2021\"\n\n\
         [package.metadata.linterna]\nmotion = \"Tilt to steer.\"\n",
    )
    .unwrap();
    std::fs::write(
        root.join("Cargo.toml"),
        "[workspace]\nmembers = [\"crates/*\"]\nresolver = \"2\"\n",
    )
    .unwrap();
    let (dir, _) = write_spec(&root, "tilt", None).unwrap();
    let spec = std::fs::read_to_string(dir.join("project.yml")).unwrap();
    let _ = std::fs::remove_dir_all(&root);
    assert!(
        spec.contains("NSMotionUsageDescription: \"Tilt to steer.\"\n"),
        "{spec}"
    );
}
