//! Only a package that asks gets the Info.plist key for more than 60 frames a second, in both kinds of iOS app.

use devtools::frame_rate::{allow_fastest, wants_fastest};
use devtools::ios::{IosPlist, Orientation};
use devtools::ios_xcode::XcodeProject;
use serde_json::{Value, json};

const KEY: &str = "CADisableMinimumFrameDurationOnPhone";

fn asks(frame_rate: Value) -> Result<bool, String> {
    let linterna = match frame_rate {
        Value::Null => json!({}),
        rate => json!({ "frame-rate": rate }),
    };
    let package = json!({ "name": "coin_rush", "metadata": { "linterna": linterna } });
    wants_fastest(&json!({ "packages": [package] }), "coin_rush").map_err(|e| e.to_string())
}

#[test]
fn a_package_asks_in_its_manifest() {
    assert_eq!(asks(Value::Null), Ok(false));
    assert_eq!(asks(json!("standard")), Ok(false));
    assert_eq!(asks(json!("fastest")), Ok(true));
    let problem = asks(json!(120)).unwrap_err();
    assert!(problem.contains("\"standard\" or \"fastest\""), "{problem}");
}

#[test]
fn the_app_bundles_plist_gets_the_key_and_keeps_the_rest() {
    let plain = IosPlist {
        name: "Coin Rush",
        identifier: "dev.seriousbusiness.CoinRush",
        executable: "coin_rush",
        version: "0.3.0",
    }
    .to_xml_with(Orientation::Portrait, Some("Tilt to steer"));
    assert!(!plain.contains(KEY));
    let fast = allow_fastest(&plain).unwrap();
    let line = format!("    <key>{KEY}</key>\n    <true/>\n");
    assert_eq!(fast.replace(&line, ""), plain);
    assert!(fast.ends_with(&format!("{line}</dict>\n</plist>\n")));
    assert!(allow_fastest("").is_err());
}

#[test]
fn the_xcode_project_gets_the_key_among_its_plist_properties() {
    let project = |fastest| {
        XcodeProject::new("coin_rush", "../..")
            .with_fastest_frames(fastest)
            .project_yml()
    };
    let (plain, fast) = (project(false), project(true));
    assert_eq!(plain, XcodeProject::new("coin_rush", "../..").project_yml());
    assert!(!plain.contains(KEY));
    let line = format!("        {KEY}: true\n");
    assert_eq!(fast.replace(&line, ""), plain);
    let (key, settings) = (fast.find(&line), fast.find("    settings:\n      base:"));
    let info = fast.find("      properties:\n");
    assert!(info < key && key < settings, "{fast}");
}
