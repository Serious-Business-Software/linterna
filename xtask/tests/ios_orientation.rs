//! A game's orientation reaches its iOS app (M-32): `orientation = "portrait"` under `[package.metadata.linterna]`
//! makes `cargo xtask ios` and its Xcode project lock the app upright; without it the app is landscape as before.

use std::path::Path;
use xtask::ios::{IosPlist, Orientation};
use xtask::ios_xcode::XcodeProject;

fn repo() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap()
}

fn plist(orientation: Orientation) -> String {
    IosPlist {
        name: "Garland",
        identifier: "dev.seriousbusiness.Garland",
        executable: "garland",
        version: "0.3.0",
    }
    .to_xml_in(orientation)
}

#[test]
fn a_portrait_plist_is_upright_on_phones_and_both_ways_up_on_tablets() {
    let xml = plist(Orientation::Portrait);
    assert!(xml.contains(
        "<key>UISupportedInterfaceOrientations</key>\n    <array>\n        \
         <string>UIInterfaceOrientationPortrait</string>\n    </array>"
    ));
    assert!(xml.contains(
        "<key>UISupportedInterfaceOrientations~ipad</key>\n    <array>\n        \
         <string>UIInterfaceOrientationPortrait</string>\n        \
         <string>UIInterfaceOrientationPortraitUpsideDown</string>\n    </array>"
    ));
    assert!(!xml.contains("Landscape"));
    assert_eq!(plist(Orientation::Landscape), {
        IosPlist {
            name: "Garland",
            identifier: "dev.seriousbusiness.Garland",
            executable: "garland",
            version: "0.3.0",
        }
        .to_xml()
    });
}

#[test]
fn a_portrait_project_lists_only_portrait_orientations() {
    let yml = XcodeProject::new("garland", "../..")
        .with_orientation(Orientation::Portrait)
        .project_yml();
    let block = "        UISupportedInterfaceOrientations:\n          - UIInterfaceOrientationPortrait\n        \
                 UISupportedInterfaceOrientations~ipad:\n          - UIInterfaceOrientationPortrait\n          \
                 - UIInterfaceOrientationPortraitUpsideDown\n";
    assert!(yml.contains(block), "{yml}");
    assert!(!yml.contains("Landscape"));
    let landscape = XcodeProject::new("wickwood", "../..");
    assert_eq!(
        landscape.project_yml(),
        XcodeProject::new("wickwood", "../..")
            .with_orientation(Orientation::Landscape)
            .project_yml()
    );
}

#[test]
fn the_orientation_comes_from_the_package_metadata() {
    let metadata = serde_json::json!({
        "packages": [
            {"name": "plain", "metadata": null},
            {"name": "upright", "metadata": {"linterna": {"orientation": "portrait"}}},
            {"name": "sideways", "metadata": {"linterna": {"orientation": "landscape"}}},
            {"name": "sloped", "metadata": {"linterna": {"orientation": "diagonal"}}},
        ]
    });
    let of = |name| Orientation::from_metadata(&metadata, name);
    assert_eq!(of("plain").unwrap(), Orientation::Landscape);
    assert_eq!(of("upright").unwrap(), Orientation::Portrait);
    assert_eq!(of("sideways").unwrap(), Orientation::Landscape);
    let bad = of("sloped").unwrap_err().to_string();
    assert!(bad.contains("\"landscape\" or \"portrait\""), "{bad}");
    assert!(of("missing").is_err());
}

#[test]
fn garland_is_portrait_and_wickwood_landscape() {
    assert_eq!(
        Orientation::of_package(repo(), "garland").unwrap(),
        Orientation::Portrait
    );
    assert_eq!(
        Orientation::of_package(repo(), "wickwood").unwrap(),
        Orientation::Landscape
    );
}
