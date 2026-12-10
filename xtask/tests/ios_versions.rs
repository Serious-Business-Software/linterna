//! Each game's own version reaches its Xcode project (Q3-1): `MARKETING_VERSION` is the package's version as cargo
//! reports it (its own `version`, or the workspace's for `version.workspace = true`), and `CURRENT_PROJECT_VERSION`
//! is `ios_build` under `[package.metadata.linterna]`, 1 when it is not set.

use std::path::Path;
use xtask::ios::IosVersion;
use xtask::ios_xcode::XcodeProject;

fn repo() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap()
}

#[test]
fn the_version_and_build_come_from_the_package() {
    let metadata = serde_json::json!({
        "packages": [
            {"name": "plain", "version": "0.4.0", "metadata": null},
            {"name": "shipped", "version": "1.2.3", "metadata": {"linterna": {"ios_build": 7}}},
            {"name": "zero", "version": "1.0.0", "metadata": {"linterna": {"ios_build": 0}}},
            {"name": "words", "version": "1.0.0", "metadata": {"linterna": {"ios_build": "two"}}},
        ]
    });
    let of = |name| IosVersion::from_metadata(&metadata, name);
    assert_eq!(
        of("plain").unwrap(),
        IosVersion {
            marketing: "0.4.0".into(),
            build: 1
        }
    );
    assert_eq!(
        of("shipped").unwrap(),
        IosVersion {
            marketing: "1.2.3".into(),
            build: 7
        }
    );
    for bad in ["zero", "words"] {
        let error = of(bad).unwrap_err().to_string();
        assert!(error.contains("ios_build"), "{error}");
    }
    assert!(of("missing").is_err());
}

#[test]
fn the_project_carries_the_version_and_build() {
    let version = IosVersion {
        marketing: "1.2.3".into(),
        build: 7,
    };
    let yml = XcodeProject::new("coin_rush", "../..")
        .with_version(&version)
        .project_yml();
    for line in [
        "        MARKETING_VERSION: \"1.2.3\"",
        "        CURRENT_PROJECT_VERSION: \"7\"",
    ] {
        assert!(yml.lines().any(|l| l == line), "missing {line:?} in\n{yml}");
    }
}

#[test]
fn garland_and_wickwood_use_the_workspace_version_and_build_one() {
    for (package, folder) in [("garland", "Garland"), ("wickwood", "Wickwood")] {
        let version = IosVersion::of_package(repo(), package).unwrap();
        assert_eq!(version.marketing, env!("CARGO_PKG_VERSION"));
        assert_eq!(version.build, 1);
        let project = XcodeProject::new(package, "../..")
            .with_orientation(xtask::ios::Orientation::of_package(repo(), package).unwrap())
            .with_version(&version);
        let committed =
            std::fs::read_to_string(repo().join("ios").join(folder).join("project.yml")).unwrap();
        assert_eq!(project.project_yml(), committed);
    }
}
