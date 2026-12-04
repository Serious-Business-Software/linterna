//! Desktop text: platform key text and IME commits enter one deduplicated text stream.

use runtime::input::{DesktopText, TextEvent, TextReport};
use winit::event::Ime;

fn translate(reports: impl IntoIterator<Item = TextReport>) -> (DesktopText, Vec<TextEvent>) {
    let mut desktop = DesktopText::new();
    let mut out = Vec::new();
    for report in reports {
        desktop.translate(report, &mut out);
    }
    (desktop, out)
}

#[test]
fn platform_key_text_and_the_matching_ime_commit_are_one_event() {
    let mut desktop = DesktopText::new();
    let mut out = Vec::new();
    desktop.translate(TextReport::Key("e\u{301}".into()), &mut out);
    desktop.translate_ime(&Ime::Commit("e\u{301}".into()), &mut out);
    assert_eq!(out, [TextEvent::Commit("e\u{301}".into())]);
}

#[test]
fn different_key_text_and_commit_both_arrive_in_order() {
    let (_, out) = translate([TextReport::Key("a".into()), TextReport::Commit("b".into())]);
    assert_eq!(
        out,
        [TextEvent::Commit("a".into()), TextEvent::Commit("b".into()),]
    );
}

#[test]
fn key_text_waits_for_one_flush_when_no_ime_commit_arrives() {
    let (mut desktop, out) = translate([TextReport::Key("a".into()), TextReport::Key("b".into())]);
    assert!(out.is_empty());
    let mut out = Vec::new();
    desktop.flush(&mut out);
    assert_eq!(out, [TextEvent::Commit("ab".into())]);
    let mut again = Vec::new();
    desktop.flush(&mut again);
    assert!(again.is_empty());
}

#[test]
fn empty_reports_never_emit_text() {
    let (mut desktop, out) = translate([
        TextReport::Key(String::new()),
        TextReport::Commit(String::new()),
    ]);
    assert!(out.is_empty());
    let mut flushed = Vec::new();
    desktop.flush(&mut flushed);
    assert!(flushed.is_empty());
}

#[test]
fn deduplication_resets_after_each_commit() {
    let mut desktop = DesktopText::new();
    let mut out = Vec::new();
    desktop.translate(TextReport::Key("a".into()), &mut out);
    desktop.flush(&mut out);
    desktop.translate(TextReport::Key("a".into()), &mut out);
    desktop.translate(TextReport::Commit("a".into()), &mut out);
    assert_eq!(
        out,
        [TextEvent::Commit("a".into()), TextEvent::Commit("a".into()),]
    );
}
