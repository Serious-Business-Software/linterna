use std::path::PathBuf;
use xtask::bundle::{Game, InfoPlist, Target, bundle_identifier, bundle_paths};

#[test]
fn plist_contains_the_bundle_metadata_and_escapes_text() {
    let plist = InfoPlist {
        name: "Pong & <Friends> \"Tonight\" 'Special'",
        identifier: "dev.linterna.pong",
        executable: "pong",
        version: "1.2.3",
    }
    .to_xml();

    for (key, value) in [
        (
            "CFBundleName",
            "Pong &amp; &lt;Friends&gt; &quot;Tonight&quot; &apos;Special&apos;",
        ),
        ("CFBundleIdentifier", "dev.linterna.pong"),
        ("CFBundleExecutable", "pong"),
        ("CFBundleShortVersionString", "1.2.3"),
        ("CFBundlePackageType", "APPL"),
        ("LSMinimumSystemVersion", "13.0"),
    ] {
        assert!(plist.contains(&format!("<key>{key}</key>\n    <string>{value}</string>")));
    }
    assert!(plist.contains("<key>NSHighResolutionCapable</key>\n    <true/>"));
}

#[test]
fn identifiers_have_a_lowercase_ascii_game_suffix() {
    assert_eq!(bundle_identifier("Pong").unwrap(), "dev.linterna.pong");
    assert_eq!(
        bundle_identifier("  LANTERN & Friends_2!! ").unwrap(),
        "dev.linterna.lantern-friends-2"
    );
    assert!(bundle_identifier("& / !").is_none());
}

#[test]
fn mac_and_web_layouts_have_the_expected_paths() {
    for (slug, name) in [("pong", "Pong"), ("lantern", "Lantern")] {
        let game: Game = slug.parse().unwrap();
        let contents = PathBuf::from(format!("dist/mac/{name}.app/Contents"));
        assert_eq!(
            bundle_paths(game, Target::Mac),
            [
                contents.join("MacOS").join(slug),
                contents.join("Info.plist"),
                contents.join("Resources"),
            ]
        );
        let web = PathBuf::from(format!("dist/web-bundle/{slug}"));
        assert_eq!(
            bundle_paths(game, Target::Web),
            [
                web.join("index.html"),
                web.join("linterna_web.js"),
                web.join("linterna_web_bg.wasm"),
                web.join("README.md"),
            ]
        );
    }
}

#[test]
fn unknown_games_report_the_valid_names() {
    let result = "missing".parse::<Game>();
    let message = result.err().expect("unknown game must fail").to_string();
    assert_eq!(
        message,
        "unknown game \"missing\"; valid games: pong, lantern"
    );
}
