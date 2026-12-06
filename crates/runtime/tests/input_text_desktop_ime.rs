//! Desktop IME: preedit lifecycle, composition clearing, and commit ordering.

use runtime::input::{DesktopText, TextEvent, TextReport};
use winit::event::Ime;

fn translate(ime: impl IntoIterator<Item = Ime>) -> (DesktopText, Vec<TextEvent>) {
    let mut desktop = DesktopText::new();
    let mut out = Vec::new();
    for event in ime {
        desktop.translate_ime(&event, &mut out);
    }
    (desktop, out)
}

#[test]
fn preedits_and_their_commit_keep_arrival_order() {
    let (_, out) = translate([
        Ime::Enabled,
        Ime::Preedit("に".into(), None),
        Ime::Preedit("にほ".into(), None),
        Ime::Preedit(String::new(), None),
        Ime::Commit("日本".into()),
    ]);
    assert_eq!(
        out,
        [
            TextEvent::Preedit("に".into()),
            TextEvent::Preedit("にほ".into()),
            TextEvent::Preedit(String::new()),
            TextEvent::Commit("日本".into()),
        ]
    );
}

#[test]
fn a_commit_clears_the_active_preedit_before_it_commits() {
    let (desktop, out) = translate([
        Ime::Enabled,
        Ime::Preedit("に".into(), None),
        Ime::Commit("日本".into()),
    ]);
    assert_eq!(
        out,
        [
            TextEvent::Preedit("に".into()),
            TextEvent::Preedit(String::new()),
            TextEvent::Commit("日本".into()),
        ]
    );
    assert!(!desktop.is_composing());
}

#[test]
fn key_text_is_ignored_while_composing() {
    let mut desktop = DesktopText::new();
    let mut out = Vec::new();
    desktop.translate_ime(&Ime::Enabled, &mut out);
    desktop.translate_ime(&Ime::Preedit("に".into(), None), &mut out);
    desktop.translate(TextReport::Key("n".into()), &mut out);
    desktop.translate_ime(&Ime::Commit("に".into()), &mut out);
    assert_eq!(
        out,
        [
            TextEvent::Preedit("に".into()),
            TextEvent::Preedit(String::new()),
            TextEvent::Commit("に".into()),
        ]
    );
}

#[test]
fn key_text_before_a_preedit_flushes_first() {
    let mut desktop = DesktopText::new();
    let mut out = Vec::new();
    desktop.translate(TextReport::Key("a".into()), &mut out);
    desktop.translate_ime(&Ime::Preedit("に".into(), None), &mut out);
    assert_eq!(
        out,
        [
            TextEvent::Commit("a".into()),
            TextEvent::Preedit("に".into()),
        ]
    );
}

#[test]
fn disabling_the_ime_clears_and_flushes() {
    let (desktop, out) = translate([
        Ime::Enabled,
        Ime::Preedit("x".into(), None),
        Ime::Commit(String::new()),
        Ime::Preedit("y".into(), None),
        Ime::Disabled,
    ]);
    assert_eq!(
        out,
        [
            TextEvent::Preedit("x".into()),
            TextEvent::Preedit(String::new()),
            TextEvent::Preedit("y".into()),
            TextEvent::Preedit(String::new()),
        ]
    );
    assert!(!desktop.is_composing());
}

#[test]
fn an_empty_preedit_without_a_composition_is_silent() {
    let (_, out) = translate([
        Ime::Enabled,
        Ime::Preedit(String::new(), None),
        Ime::Commit(String::new()),
        Ime::Disabled,
    ]);
    assert!(out.is_empty());
}
