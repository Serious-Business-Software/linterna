//! Garland's Xcode project (M-34), made with `cargo xtask ios garland --xcode`, is committed under `ios/Garland/`
//! and is exactly the generator's output for an upright game, so nothing in it is a hand edit the generator would
//! lose.

use std::path::Path;
use xtask::ios::Orientation;
use xtask::ios_xcode::XcodeProject;

fn repo() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap()
}

fn committed(file: &str) -> String {
    std::fs::read_to_string(repo().join("ios/Garland").join(file))
        .unwrap_or_else(|e| panic!("ios/Garland/{file}: {e}"))
}

#[test]
fn garland_project_is_the_generator_output() {
    let orientation = Orientation::of_package(repo(), "garland").unwrap();
    assert_eq!(orientation, Orientation::Portrait);
    let project = XcodeProject::new("garland", "../..").with_orientation(orientation);
    assert_eq!(project.name(), "Garland");
    assert_eq!(project.project_yml(), committed("project.yml"));
    assert_eq!(project.build_script(), committed("build-rust.sh"));
}

#[test]
fn xcodegen_made_an_upright_app() {
    let plist = committed("Info.plist");
    assert!(plist.contains("<string>UIInterfaceOrientationPortrait</string>"));
    assert!(!plist.contains("Landscape"));
    assert!(plist.contains("<string>Garland</string>"));
    let pbxproj = committed("Garland.xcodeproj/project.pbxproj");
    assert!(pbxproj.contains("PRODUCT_BUNDLE_IDENTIFIER = dev.seriousbusiness.Garland;"));
}
