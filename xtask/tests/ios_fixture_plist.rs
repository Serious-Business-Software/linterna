//! The iOS app bundle's names and Info.plist (F-142, F-150, F-155, M-32), from `devtools::ios`, for a fixture game:
//! the plist names the app and escapes text, a game is landscape or upright on phones and may be resized, on tablets
//! to any shape (resize and fold contract), one window scene uses the engine's delegate, and bundle ids run the display name's words
//! together under the company prefix.

use devtools::ios::{
    IosPlist, IosTarget, Orientation, app_dir, display_name, ios_bundle_identifier,
};
use std::path::PathBuf;

fn plist(orientation: Orientation) -> String {
    IosPlist {
        name: "Coin & <Rush>",
        identifier: "dev.seriousbusiness.CoinRush",
        executable: "coin_rush",
        version: "0.3.0",
    }
    .to_xml_in(orientation)
}

const EVERY_WAY_ON_A_TABLET: &str = "<key>UISupportedInterfaceOrientations~ipad</key>\n    <array>\n        \
     <string>UIInterfaceOrientationPortrait</string>\n        \
     <string>UIInterfaceOrientationPortraitUpsideDown</string>\n        \
     <string>UIInterfaceOrientationLandscapeLeft</string>\n        \
     <string>UIInterfaceOrientationLandscapeRight</string>\n    </array>";

#[test]
fn the_plist_names_the_app_and_escapes_text() {
    let plist = plist(Orientation::Landscape);
    for (key, value) in [
        ("CFBundleName", "Coin &amp; &lt;Rush&gt;"),
        ("CFBundleDisplayName", "Coin &amp; &lt;Rush&gt;"),
        ("CFBundleIdentifier", "dev.seriousbusiness.CoinRush"),
        ("CFBundleExecutable", "coin_rush"),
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
fn a_landscape_app_is_landscape_on_phones_and_any_shape_on_tablets() {
    let plist = plist(Orientation::Landscape);
    assert!(plist.contains(
        "<key>UISupportedInterfaceOrientations</key>\n    <array>\n        \
         <string>UIInterfaceOrientationLandscapeLeft</string>\n        \
         <string>UIInterfaceOrientationLandscapeRight</string>\n    </array>"
    ));
    assert!(plist.contains(EVERY_WAY_ON_A_TABLET));
    assert!(plist.contains(
        "<key>UIDeviceFamily</key>\n    <array>\n        <integer>1</integer>\n        <integer>2</integer>\n    </array>"
    ));
    assert!(plist.contains("<key>UIStatusBarHidden</key>\n    <true/>"));
    assert!(!plist.contains("UIRequiresFullScreen"), "it may be resized");
    assert!(plist.contains("<key>UILaunchScreen</key>\n    <dict/>"));
    let default = IosPlist {
        name: "Coin & <Rush>",
        identifier: "dev.seriousbusiness.CoinRush",
        executable: "coin_rush",
        version: "0.3.0",
    }
    .to_xml();
    assert_eq!(default, plist, "landscape is the default");
}

#[test]
fn a_portrait_app_is_upright_on_phones_and_any_shape_on_tablets() {
    let xml = plist(Orientation::Portrait);
    assert!(xml.contains(
        "<key>UISupportedInterfaceOrientations</key>\n    <array>\n        \
         <string>UIInterfaceOrientationPortrait</string>\n    </array>"
    ));
    assert!(xml.contains(EVERY_WAY_ON_A_TABLET));
    assert!(!xml.contains("UIRequiresFullScreen"), "it may be resized");
}

#[test]
fn one_window_scene_uses_the_engines_delegate() {
    let manifest = "    <key>UIApplicationSceneManifest</key>\n    <dict>\n        \
        <key>UIApplicationSupportsMultipleScenes</key>\n        <false/>\n        \
        <key>UISceneConfigurations</key>\n        <dict>\n            \
        <key>UIWindowSceneSessionRoleApplication</key>\n            <array>\n                <dict>\n                    \
        <key>UISceneConfigurationName</key>\n                    <string>Default</string>\n                    \
        <key>UISceneDelegateClassName</key>\n                    <string>LinternaSceneDelegate</string>\n                \
        </dict>\n            </array>\n        </dict>\n    </dict>\n";
    for orientation in [Orientation::Landscape, Orientation::Portrait] {
        let xml = plist(orientation);
        assert!(xml.contains(manifest), "{xml}");
    }
}

#[test]
fn names_ids_targets_and_paths() {
    assert_eq!(display_name("coin_rush"), "Coin Rush");
    assert_eq!(display_name("tg-game"), "Tg Game");
    assert_eq!(
        ios_bundle_identifier("coin_rush"),
        "dev.seriousbusiness.CoinRush"
    );
    assert_eq!(ios_bundle_identifier("pong-2"), "dev.seriousbusiness.Pong2");
    assert_eq!(IosTarget::Simulator.triple(), "aarch64-apple-ios-sim");
    assert_eq!(IosTarget::Device.triple(), "aarch64-apple-ios");
    assert_eq!(
        app_dir("coin_rush", IosTarget::Simulator),
        PathBuf::from("dist/ios/simulator/Coin Rush.app")
    );
    assert_eq!(
        app_dir("coin_rush", IosTarget::Device),
        PathBuf::from("dist/ios/device/Coin Rush.app")
    );
}
