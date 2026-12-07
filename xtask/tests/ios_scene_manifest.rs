//! Apps built with the iOS 27 SDK must adopt the UIKit scene life cycle or they fail to launch (F-155), so the
//! Info.plist names one window scene configuration whose delegate is the engine's `LinternaSceneDelegate`.

use xtask::ios::IosPlist;

#[test]
fn the_plist_declares_one_window_scene_with_the_engines_delegate() {
    let plist = IosPlist {
        name: "Wickwood",
        identifier: "dev.seriousbusiness.Wickwood",
        executable: "wickwood",
        version: "0.3.0",
    }
    .to_xml();
    let manifest = "    <key>UIApplicationSceneManifest</key>\n    <dict>\n        \
        <key>UIApplicationSupportsMultipleScenes</key>\n        <false/>\n        \
        <key>UISceneConfigurations</key>\n        <dict>\n            \
        <key>UIWindowSceneSessionRoleApplication</key>\n            <array>\n                <dict>\n                    \
        <key>UISceneConfigurationName</key>\n                    <string>Default</string>\n                    \
        <key>UISceneDelegateClassName</key>\n                    <string>LinternaSceneDelegate</string>\n                \
        </dict>\n            </array>\n        </dict>\n    </dict>\n";
    assert!(plist.contains(manifest), "{plist}");
}
