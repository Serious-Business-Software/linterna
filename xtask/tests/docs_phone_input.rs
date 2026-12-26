//! The documentation names every touch mode and says what a phone game sets, what each platform needs of it, and which
//! devices it has been tried on (PH-12b, PH-14).

use std::path::Path;

fn page(path: &str) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    std::fs::read_to_string(root.join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

fn says(path: &str, needles: &[&str]) {
    let text = page(path);
    for needle in needles {
        assert!(text.contains(needle), "{path} does not say {needle:?}");
    }
}

#[test]
fn every_touch_mode_has_a_row() {
    let source = page("crates/game/src/platform.rs");
    let from = source.find("pub enum TouchMode {").unwrap();
    let body = &source[from..from + source[from..].find("\n}").unwrap()];
    let modes: Vec<&str> = body
        .lines()
        .filter_map(|line| line.trim().strip_suffix(','))
        .filter(|name| name.chars().all(char::is_alphanumeric))
        .collect();
    assert!(modes.contains(&"Fingers") && modes.len() > 4, "{modes:?}");
    let touch = page("docs/site/build/touch-modes.md");
    for mode in modes {
        let rows = touch.matches(&format!("\n| `{mode}` |")).count();
        assert_eq!(
            rows, 2,
            "{mode} is in the table of modes and in the table of platforms"
        );
    }
}

#[test]
fn a_phone_game_can_be_set_up_from_the_page() {
    says(
        "docs/site/build/motion-and-haptics.md",
        &[
            "const MOTION: bool = true",
            "[package.metadata.linterna]\nmotion = ",
            "NSMotionUsageDescription",
            "https",
            "allow=\"accelerometer; gyroscope\"",
            "must be generated again",
            "have been tried on one iPhone 17 Pro",
            "They have not been tried on an iPad, on an Android device",
            "has been compiled and never run",
            "cargo xtask ios samples --xcode",
        ],
    );
}

#[test]
fn the_platform_and_agent_pages_know_the_new_inputs() {
    says(
        "docs/site/platforms/ios.md",
        &["Game::MOTION", "ctx.haptic"],
    );
    says(
        "docs/site/platforms/android.md",
        &["Game::MOTION", "have not been tried on a device"],
    );
    says("docs/site/platforms/web.md", &["Game::MOTION", "https"]);
    says(
        "docs/site/reference/known-gaps.md",
        &["have not been tried on a real phone"],
    );
    for agent in ["docs/site/agent/overview.md", "docs/AGENT-INTERFACE.md"] {
        says(agent, &["`motion`", "`fingers`"]);
    }
}
