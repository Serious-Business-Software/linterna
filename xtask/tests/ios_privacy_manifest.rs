//! The generated iOS project and app bundle carry a privacy manifest declaring only the required-reason APIs the
//! engine uses: file timestamps inside the app container and elapsed time from the system boot clock.

use devtools::ios::{
    IosPlist, IosTarget, Orientation, PRIVACY_MANIFEST, PRIVACY_MANIFEST_FILE, app_dir,
    write_app_bundle,
};
use devtools::ios_xcode::write_spec;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};

const FIXTURE: &str = include_str!("data/ios-privacy-manifest.txt");

static COUNTER: AtomicU32 = AtomicU32::new(0);

struct ScratchDir(PathBuf);

impl ScratchDir {
    fn new(tag: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!(
            "xtask-ios-privacy-{tag}-{}-{nanos}-{n}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn fixture_repo(tag: &str) -> ScratchDir {
    let scratch = ScratchDir::new(tag);
    let dir = scratch.path();
    std::fs::create_dir_all(dir.join("crates/tg_game/src")).unwrap();
    std::fs::write(dir.join("crates/tg_game/src/main.rs"), "fn main() {}\n").unwrap();
    std::fs::write(
        dir.join("crates/tg_game/Cargo.toml"),
        "[package]\nname = \"tg_game\"\nversion = \"1.4.0\"\nedition = \"2021\"\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("Cargo.toml"),
        "[workspace]\nmembers = [\"crates/*\"]\nresolver = \"2\"\n",
    )
    .unwrap();
    scratch
}

#[test]
fn the_generated_project_lists_and_writes_the_privacy_manifest() {
    let root = fixture_repo("project");
    let (dir, _) = write_spec(root.path(), "tg_game", None).unwrap();
    let manifest = std::fs::read_to_string(dir.join(PRIVACY_MANIFEST_FILE)).unwrap();
    assert_eq!(manifest, PRIVACY_MANIFEST);
    let sources_only =
        "    sources:\n      - path: PrivacyInfo.xcprivacy\n        buildPhase: resources\n";
    let yml = std::fs::read_to_string(dir.join("project.yml")).unwrap();
    assert!(
        yml.contains(sources_only),
        "the project does not include the privacy manifest under sources:\n{yml}"
    );

    let with_assets = root.path().join("apple/TgGame");
    std::fs::create_dir_all(with_assets.join("Assets.xcassets")).unwrap();
    // Pre-seed a stale manifest to confirm regeneration overwrites it.
    std::fs::write(with_assets.join(PRIVACY_MANIFEST_FILE), "stale").unwrap();
    let (dir, _) = write_spec(root.path(), "tg_game", Some(&with_assets)).unwrap();
    assert_eq!(
        std::fs::read_to_string(dir.join(PRIVACY_MANIFEST_FILE)).unwrap(),
        PRIVACY_MANIFEST
    );
    let sources_both = "    sources:\n      - path: Assets.xcassets\n      - path: PrivacyInfo.xcprivacy\n        buildPhase: resources\n";
    let yml = std::fs::read_to_string(dir.join("project.yml")).unwrap();
    assert!(
        yml.contains(sources_both),
        "the project with assets does not list both under sources:\n{yml}"
    );
}

#[test]
fn the_app_bundle_assembly_writes_the_privacy_manifest() {
    let root = fixture_repo("bundle");
    let binary = root.path().join("target/tg_game");
    std::fs::create_dir_all(binary.parent().unwrap()).unwrap();
    std::fs::write(&binary, b"fake executable").unwrap();
    let plist = IosPlist {
        name: "Tg Game",
        identifier: "dev.seriousbusiness.TgGame",
        executable: "tg_game",
        version: "1.4.0",
    };
    let app = root.path().join(app_dir("tg_game", IosTarget::Simulator));
    write_app_bundle(&app, &binary, &plist, Orientation::Portrait).unwrap();

    assert_eq!(
        std::fs::read(app.join("tg_game")).unwrap(),
        b"fake executable"
    );
    assert_eq!(
        std::fs::read_to_string(app.join(PRIVACY_MANIFEST_FILE)).unwrap(),
        PRIVACY_MANIFEST
    );
    assert_eq!(
        std::fs::read_to_string(app.join("Info.plist")).unwrap(),
        plist.to_xml_in(Orientation::Portrait)
    );
}

fn pipe_to(program: &str, args: &[&str], input: &str) -> std::io::Result<std::process::Output> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(input.as_bytes())?;
    }
    child.wait_with_output()
}

fn parse_plist(text: &str) -> serde_json::Value {
    let mac_out = if cfg!(target_os = "macos") {
        pipe_to("plutil", &["-convert", "json", "-o", "-", "--", "-"], text)
            .ok()
            .filter(|o| o.status.success())
    } else {
        None
    };
    let output = mac_out.unwrap_or_else(|| {
        pipe_to(
            "python3",
            &[
                "-c",
                "import json, plistlib, sys; print(json.dumps(plistlib.loads(sys.stdin.buffer.read())))",
            ],
            text,
        )
        .expect("plutil or python3 is needed to parse the privacy manifest")
    });
    assert!(
        output.status.success(),
        "the manifest is not a valid plist: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).expect("the parsed plist is JSON")
}

#[test]
fn the_manifest_matches_the_reviewed_fixture_and_declares_only_the_used_apis() {
    assert_eq!(PRIVACY_MANIFEST, FIXTURE);
    let parsed = parse_plist(PRIVACY_MANIFEST);
    assert_eq!(parsed["NSPrivacyTracking"], serde_json::json!(false));
    assert_eq!(parsed["NSPrivacyTrackingDomains"], serde_json::json!([]));
    assert_eq!(parsed["NSPrivacyCollectedDataTypes"], serde_json::json!([]));
    assert_eq!(
        parsed["NSPrivacyAccessedAPITypes"],
        serde_json::json!([
            {
                "NSPrivacyAccessedAPIType": "NSPrivacyAccessedAPICategoryFileTimestamp",
                "NSPrivacyAccessedAPITypeReasons": ["C617.1"]
            },
            {
                "NSPrivacyAccessedAPIType": "NSPrivacyAccessedAPICategorySystemBootTime",
                "NSPrivacyAccessedAPITypeReasons": ["35F9.1"]
            }
        ])
    );
    assert_eq!(parsed.as_object().unwrap().len(), 4);
}
