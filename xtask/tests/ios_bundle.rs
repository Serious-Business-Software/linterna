//! `cargo xtask ios <game>` packages a game crate as an iOS app bundle (F-142).

use std::path::PathBuf;
use xtask::ios::{IosPlist, IosTarget, app_dir, display_name};

fn plist() -> String {
    IosPlist {
        name: "Wick & <Wood>",
        identifier: "dev.linterna.wickwood",
        executable: "wickwood",
        version: "0.3.0",
    }
    .to_xml()
}

#[test]
fn the_plist_names_the_app_and_escapes_text() {
    let plist = plist();
    for (key, value) in [
        ("CFBundleName", "Wick &amp; &lt;Wood&gt;"),
        ("CFBundleDisplayName", "Wick &amp; &lt;Wood&gt;"),
        ("CFBundleIdentifier", "dev.linterna.wickwood"),
        ("CFBundleExecutable", "wickwood"),
        ("CFBundleShortVersionString", "0.3.0"),
        ("CFBundleVersion", "0.3.0"),
        ("CFBundlePackageType", "APPL"),
        ("MinimumOSVersion", "16.0"),
    ] {
        assert!(
            plist.contains(&format!("<key>{key}</key>\n    <string>{value}</string>")),
            "{key} missing from\n{plist}"
        );
    }
}

#[test]
fn the_app_is_landscape_full_screen_on_phones_and_tablets() {
    let plist = plist();
    for orientations in [
        "UISupportedInterfaceOrientations",
        "UISupportedInterfaceOrientations~ipad",
    ] {
        assert!(plist.contains(&format!(
            "<key>{orientations}</key>\n    <array>\n        \
             <string>UIInterfaceOrientationLandscapeLeft</string>\n        \
             <string>UIInterfaceOrientationLandscapeRight</string>\n    </array>"
        )));
    }
    assert!(!plist.contains("Portrait"));
    assert!(plist.contains(
        "<key>UIDeviceFamily</key>\n    <array>\n        <integer>1</integer>\n        <integer>2</integer>\n    </array>"
    ));
    for flag in ["UIRequiresFullScreen", "UIStatusBarHidden"] {
        assert!(plist.contains(&format!("<key>{flag}</key>\n    <true/>")));
    }
    assert!(
        plist.contains("<key>UILaunchScreen</key>\n    <dict/>"),
        "an empty launch screen lets the app use the whole screen"
    );
}

#[test]
fn targets_and_paths() {
    assert_eq!(IosTarget::Simulator.triple(), "aarch64-apple-ios-sim");
    assert_eq!(IosTarget::Device.triple(), "aarch64-apple-ios");
    assert_eq!(display_name("wickwood"), "Wickwood");
    assert_eq!(display_name("coin_rush"), "Coin Rush");
    assert_eq!(
        app_dir("coin_rush", IosTarget::Simulator),
        PathBuf::from("dist/ios/simulator/Coin Rush.app")
    );
    assert_eq!(
        app_dir("wickwood", IosTarget::Device),
        PathBuf::from("dist/ios/device/Wickwood.app")
    );
}
