//! The text iOS shows when a game asks for the camera: `camera` in the game's manifest becomes
//! `NSCameraUsageDescription` in the app bundle and in the Xcode project, and a game without it gets neither.

use devtools::ios::{IosPlist, Orientation, camera_text};
use devtools::ios_xcode::XcodeProject;

const KEY: &str = "NSCameraUsageDescription";

#[test]
fn the_text_comes_from_the_manifest_and_must_say_something() {
    let metadata = serde_json::json!({"packages": [
        {"name": "still", "metadata": null},
        {"name": "gaze", "metadata": {"linterna": {"camera": "Look to aim."}}},
        {"name": "blank", "metadata": {"linterna": {"camera": " "}}},
    ]});
    assert_eq!(camera_text(&metadata, "still").unwrap(), None);
    let text = camera_text(&metadata, "gaze").unwrap();
    assert_eq!(text.as_deref(), Some("Look to aim."));
    let error = camera_text(&metadata, "blank").unwrap_err().to_string();
    assert!(error.contains("linterna.camera"), "{error}");
}

#[test]
fn the_plist_and_the_project_carry_it_only_when_asked() {
    let plist = IosPlist {
        name: "Gaze",
        identifier: "dev.example.gaze",
        executable: "gaze",
        version: "1.0.0",
    };
    let asked = plist.to_xml_asking(Orientation::Portrait, None, Some("Look & \"aim\"."));
    let line = format!("<key>{KEY}</key>\n    <string>Look &amp; &quot;aim&quot;.</string>");
    assert!(asked.contains(&line), "{asked}");
    assert!(!asked.contains("NSMotionUsageDescription"));
    assert!(!plist.to_xml_in(Orientation::Portrait).contains(KEY));

    let project = |text: Option<&str>| {
        let project = XcodeProject::new("gaze", "../..").with_camera(text.map(str::to_string));
        project.project_yml()
    };
    let line = format!("        {KEY}: \"Look to \\\"aim\\\".\"\n    settings:");
    assert!(project(Some("Look to \"aim\".")).contains(&line));
    assert!(!project(None).contains(KEY));
    assert!(!project(None).contains("{ASKS}"));
}
