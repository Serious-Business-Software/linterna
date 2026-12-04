//! Typed desktop text enters the shared stream, and the runner flushes it once per frame.

use runtime::bindings::ActionMap as LegacyMap;
use runtime::input::{Capture, HostEvent as H, RunnerInput, TextEvent, TextReport, import_legacy};

fn runner() -> RunnerInput {
    RunnerInput::new(import_legacy(&LegacyMap::default()).unwrap(), [1280, 720])
}

#[test]
fn keyboard_text_without_ime_is_flushed_once_per_frame() {
    let mut input = runner();
    input.push(H::Capture(Capture::TextField));
    input.push_text(TextReport::Key("a".into()));
    input.push_text(TextReport::Key("b".into()));

    input.begin_frame();
    let mut text = Vec::new();
    input.take_text(&mut text);
    assert_eq!(text, [TextEvent::Commit("ab".into())]);

    input.begin_frame();
    let mut again = Vec::new();
    input.take_text(&mut again);
    assert!(again.is_empty());
}

#[test]
fn an_ime_commit_still_deduplicates_the_keyboard_text() {
    let mut input = runner();
    input.push(H::Capture(Capture::TextField));
    input.push_text(TextReport::Key("e\u{301}".into()));
    input.push_text(TextReport::Commit("e\u{301}".into()));

    input.begin_frame();
    let mut text = Vec::new();
    input.take_text(&mut text);
    assert_eq!(text, [TextEvent::Commit("e\u{301}".into())]);
}
