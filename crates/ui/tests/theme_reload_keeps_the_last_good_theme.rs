//! Conformance test 19 of the UI toolkit contract: `ThemeWatch` on a temporary folder. A valid edit replaces the
//! theme, an invalid one keeps the old theme and reports once, a deletion keeps it, and the session's tick and
//! hash never change.

mod support;

use std::path::PathBuf;
use support::*;
use ui::{Contrast, Theme, ThemeWatch};

fn folder(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("linterna-theme-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn theme(text: &str) -> String {
    format!(r##"{{"colors": {{"text": "{text}", "background": "#000000"}}}}"##)
}

fn text(t: &Theme) -> Option<game::Rgba> {
    t.color("text", Contrast::Normal)
}

#[test]
fn edits_replace_failures_and_deletions_keep() {
    let dir = folder("watch");
    let path = dir.join("ui.json");
    let mut session = new_session();
    session.step(&act(game::UiAction::Focus(SETTINGS)));
    let (tick, hash) = (session.tick_index(), session.hash());

    let (mut watch, error) = ThemeWatch::new(&path, None);
    assert!(error.is_none(), "no file yet");
    assert_eq!(text(watch.theme()), text(&Theme::default()));
    assert!(watch.poll().is_none());

    std::fs::write(&path, theme("#ffffff")).unwrap();
    assert_eq!(watch.poll(), Some(Ok(())));
    assert_eq!(
        text(watch.theme()),
        Some(game::Rgba::new(255, 255, 255, 255))
    );
    assert!(watch.poll().is_none(), "unchanged");

    std::fs::write(&path, theme("#ffffff").replace("#000000", "black")).unwrap();
    let error = watch.poll().unwrap().unwrap_err();
    assert_eq!(error.pointer, "/colors/background");
    assert!(error.file.ends_with("ui.json"), "{error}");
    assert!(watch.poll().is_none(), "the same failure is reported once");
    assert_eq!(
        text(watch.theme()),
        Some(game::Rgba::new(255, 255, 255, 255))
    );

    let dim_ring = theme("#ffffff").replace("}}", "}, \"focus\": \"#202020\"}");
    std::fs::write(&path, dim_ring).unwrap();
    let low = watch.poll().unwrap().unwrap_err();
    assert!(low.message.contains("contrast"), "{low}");

    std::fs::remove_file(&path).unwrap();
    assert!(watch.poll().is_none());
    assert_eq!(
        text(watch.theme()),
        Some(game::Rgba::new(255, 255, 255, 255))
    );

    std::fs::write(&path, theme("#eeeeee")).unwrap();
    assert_eq!(watch.poll(), Some(Ok(())));
    assert_eq!(
        text(watch.theme()),
        Some(game::Rgba::new(0xee, 0xee, 0xee, 255))
    );

    assert_eq!((session.tick_index(), session.hash()), (tick, hash));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_invalid_file_at_startup_gives_the_default_and_the_error() {
    let dir = folder("start");
    let path = dir.join("ui.json");
    std::fs::write(&path, "{\"colors\": {\"text\": 1}}").unwrap();
    let (watch, error) = ThemeWatch::new(&path, None);
    assert_eq!(error.unwrap().pointer, "/colors/text");
    assert_eq!(text(watch.theme()), text(&Theme::default()));
    let _ = std::fs::remove_dir_all(&dir);
}
