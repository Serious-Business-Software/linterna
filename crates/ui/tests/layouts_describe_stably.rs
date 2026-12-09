//! Conformance test 15 of the UI toolkit contract: `describe_ui` and `Layout::describe` give the same text every
//! time for every fixture screen, and that text is frozen in `tests/data/layouts`. Set `LINTERNA_BLESS=1` to
//! write the files after a deliberate change, then review the diff.

mod support;

use game::{Game, UiTree};
use locale::{Catalog, Locale};
use std::path::PathBuf;
use support::*;
use ui::{Strings, Theme, UiEnv, UiView, describe_ui, layout};

fn catalog() -> Catalog {
    let en = Locale::parse("en").unwrap();
    let mut c = Catalog::new(en.clone());
    c.load(en, "en.json", STRINGS_EN).unwrap();
    c
}

/// Both descriptions of one screen and its warnings, as the frozen file holds them.
fn describe(state: &ShowState, catalog: &Catalog) -> String {
    let tree = UiTree::of::<Showcase>(state);
    let env = UiEnv::headless();
    let strings = Strings::new(Some(catalog), &env.locale);
    let camera = Showcase::view(state);
    let theme = Theme::default();
    let (out, warnings) = layout(&tree, &theme, &env, &strings, &UiView::new(), Some(&camera));
    let ui = describe_ui(&tree, &out, &strings);
    let mut all: Vec<String> = warnings.iter().map(|w| format!("{w:?}")).collect();
    all.extend(strings.warnings().iter().map(|w| format!("{w:?}")));
    format!("{ui}--\n{}--\n{}", out.describe(), all.join("\n"))
}

#[test]
fn every_fixture_screen_describes_as_frozen() {
    let catalog = catalog();
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/layouts");
    let bless = std::env::var_os("LINTERNA_BLESS").is_some();
    let mut wrong = Vec::new();
    for (name, state) in every_screen() {
        let text = describe(&state, &catalog);
        assert_eq!(text, describe(&state, &catalog), "{name} twice");
        let path = dir.join(format!("{name}.txt"));
        if bless {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(&path, &text).unwrap();
        }
        let frozen = std::fs::read_to_string(&path).unwrap_or_default();
        if frozen != text {
            wrong.push(format!("{name}:\n{text}"));
        }
    }
    assert!(
        wrong.is_empty(),
        "differs from the frozen text:\n{}",
        wrong.join("\n")
    );
}

#[test]
fn the_title_screen_names_what_the_agent_can_act_on() {
    let text = describe(&start(), &catalog());
    let play = format!("button #{:08x}", PLAY.0);
    let line = text.lines().find(|l| l.contains(&play)).unwrap();
    assert!(line.ends_with("\"Play\" focused"), "{line}");
}
