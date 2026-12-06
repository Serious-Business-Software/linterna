//! Web text field: focus capture, DOM composition, and committed insertions.

use runtime::input::{Capture, HostEvent, TextEvent};
use web::text::{FieldReport, FieldText};

fn text(text: &str) -> HostEvent {
    HostEvent::Text(TextEvent::Commit(text.into()))
}

fn preedit(text: &str) -> HostEvent {
    HostEvent::Text(TextEvent::Preedit(text.into()))
}

fn translate(reports: impl IntoIterator<Item = FieldReport>) -> Vec<HostEvent> {
    let mut field = FieldText::new();
    let mut out = Vec::new();
    for report in reports {
        field.translate(report, &mut out);
    }
    out
}

#[test]
fn focus_and_composition_enter_the_text_interface_in_order() {
    let out = translate([
        FieldReport::Focus,
        FieldReport::CompositionStart,
        FieldReport::CompositionUpdate("に".into()),
        FieldReport::CompositionUpdate("にほ".into()),
        FieldReport::CompositionEnd("日本".into()),
        FieldReport::Insert("日本".into()),
        FieldReport::Insert("次".into()),
    ]);
    assert_eq!(
        out,
        [
            HostEvent::Capture(Capture::TextField),
            preedit("に"),
            preedit("にほ"),
            preedit(""),
            text("日本"),
            text("次"),
        ]
    );
}

#[test]
fn composition_end_deduplicates_only_the_next_matching_input() {
    let out = translate([
        FieldReport::Focus,
        FieldReport::CompositionStart,
        FieldReport::CompositionUpdate("x".into()),
        FieldReport::CompositionEnd("x".into()),
        FieldReport::Insert("x".into()),
        FieldReport::Insert("x".into()),
    ]);
    assert_eq!(
        out,
        [
            HostEvent::Capture(Capture::TextField),
            preedit("x"),
            preedit(""),
            text("x"),
            text("x"),
        ]
    );
}

#[test]
fn blur_clears_composition_and_releases_text_capture() {
    let out = translate([
        FieldReport::Focus,
        FieldReport::CompositionUpdate("x".into()),
        FieldReport::Blur,
        FieldReport::Insert("ignored".into()),
        FieldReport::Blur,
    ]);
    assert_eq!(
        out,
        [
            HostEvent::Capture(Capture::TextField),
            preedit("x"),
            preedit(""),
            HostEvent::Capture(Capture::Play),
        ]
    );
}

#[test]
fn insertions_outside_a_composition_each_commit() {
    let out = translate([
        FieldReport::Focus,
        FieldReport::Insert("a".into()),
        FieldReport::Insert("a".into()),
        FieldReport::Insert(String::new()),
    ]);
    assert_eq!(
        out,
        [HostEvent::Capture(Capture::TextField), text("a"), text("a"),]
    );
}

#[test]
fn input_during_a_composition_is_ignored() {
    let out = translate([
        FieldReport::Focus,
        FieldReport::CompositionStart,
        FieldReport::CompositionUpdate("k".into()),
        FieldReport::Insert("k".into()),
        FieldReport::CompositionEnd("か".into()),
    ]);
    assert_eq!(
        out,
        [
            HostEvent::Capture(Capture::TextField),
            preedit("k"),
            preedit(""),
            text("か"),
        ]
    );
}

#[test]
fn an_empty_composition_end_does_not_swallow_the_next_insertion() {
    let out = translate([
        FieldReport::Focus,
        FieldReport::CompositionStart,
        FieldReport::CompositionEnd(String::new()),
        FieldReport::Insert("a".into()),
    ]);
    assert_eq!(
        out,
        [
            HostEvent::Capture(Capture::TextField),
            preedit(""),
            text("a"),
        ]
    );
}

#[test]
fn repeated_focus_does_not_repeat_capture() {
    let out = translate([
        FieldReport::Focus,
        FieldReport::Focus,
        FieldReport::CompositionUpdate("x".into()),
    ]);
    assert_eq!(out, [HostEvent::Capture(Capture::TextField), preedit("x"),]);
}

#[test]
fn text_reports_never_emit_device_events() {
    let out = translate([
        FieldReport::Focus,
        FieldReport::CompositionStart,
        FieldReport::CompositionUpdate("x".into()),
        FieldReport::CompositionEnd("x".into()),
        FieldReport::Insert("x".into()),
        FieldReport::Blur,
    ]);
    assert!(
        out.iter()
            .all(|event| matches!(event, HostEvent::Text(_) | HostEvent::Capture(_)))
    );
}
