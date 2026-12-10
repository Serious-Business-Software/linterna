//! Conformance test 26 of the UI toolkit contract: `PromptTable` labels for the keyboard, a controller and touch,
//! read from the default bindings and from rebound ones; prompt spans in rich text show the label for the kind of
//! input the player used last, and changing that kind changes nothing else.

use game::buttons;
use game::platform::InputKind;
use game::widget::{Anchor, Place, PromptControl, Size, Span, TextRef};
use game::{DrawItem, DrawList, UiTree, WidgetId};
use runtime::input::{
    ActionMap, Binding, DigitalSource, KeyCode, PadButton, PlayerBindings, default_manifest,
    prompt_label,
};
use ui::{PromptTable, Strings, Theme, UiControls, UiEnv, UiView, draw, layout};

fn table(map: &ActionMap) -> PromptTable {
    PromptTable::from_bindings(&UiControls::default(), |bit, kind| {
        prompt_label(map, bit, kind)
    })
}

fn default_map() -> ActionMap {
    ActionMap::from_profile(&default_manifest(), &Default::default()).unwrap()
}

#[test]
fn labels_follow_the_default_bindings() {
    let t = table(&default_map());
    let label = |c, k| t.label(c, k);
    use InputKind::*;
    use PromptControl::*;
    // Confirm is Action or Start: the first bound bit, Action, shows its first key.
    assert_eq!(label(Confirm, KeyboardMouse), "J");
    assert_eq!(label(Back, KeyboardMouse), "Backspace");
    assert_eq!(label(Button(buttons::START), KeyboardMouse), "Space");
    assert_eq!(
        label(Button(buttons::SECONDARY), KeyboardMouse),
        "Right click"
    );
    assert_eq!(label(Confirm, Controller), "A");
    assert_eq!(label(Back, Controller), "Select");
    assert_eq!(label(Button(buttons::INTERACT), Controller), "B");
    assert_eq!(label(Button(buttons::SLEEP), Controller), "Y");
    // Nothing is bound to a tap by default, so touch shows its own defaults.
    assert_eq!(label(Confirm, Touch), "Tap");
    assert_eq!(label(Back, Touch), "Back");
    // The tab controls are unbound by default and show their defaults.
    assert_eq!(label(NextTab, KeyboardMouse), "E");
    assert_eq!(label(PrevTab, Controller), "LB");
    // No bindings at all: the keyboard defaults of a headless host.
    let headless = PromptTable::new();
    assert_eq!(headless.label(Confirm, KeyboardMouse), "Enter");
    assert_eq!(headless.label(Button(buttons::RUN), Controller), "Run");
}

#[test]
fn labels_follow_rebound_maps() {
    let mut overrides: [PlayerBindings; 4] = Default::default();
    let button = |s: Vec<DigitalSource>| Binding::Button(s);
    overrides[0].insert(
        "action".into(),
        button(vec![
            DigitalSource::Key(KeyCode::KeyF),
            DigitalSource::Pad(PadButton::East),
        ]),
    );
    overrides[0].insert("back".into(), button(vec![DigitalSource::Tap]));
    let map = ActionMap::from_profile(&default_manifest(), &overrides).unwrap();
    let t = table(&map);
    use InputKind::*;
    use PromptControl::*;
    assert_eq!(t.label(Confirm, KeyboardMouse), "F");
    assert_eq!(t.label(Confirm, Controller), "B");
    assert_eq!(t.label(Back, Touch), "Tap");
    // Back has no key or pad button left, so the keyboard and controller show their defaults.
    assert_eq!(t.label(Back, KeyboardMouse), "Esc");
    assert_eq!(t.label(Back, Controller), "B");
    // A second player's rebinding changes nothing: prompts read player one.
    let mut second: [PlayerBindings; 4] = Default::default();
    second[1].insert(
        "action".into(),
        button(vec![DigitalSource::Key(KeyCode::KeyQ)]),
    );
    let map = ActionMap::from_profile(&default_manifest(), &second).unwrap();
    assert_eq!(table(&map), table(&default_map()));
}

const HINT: WidgetId = WidgetId::of("hint", 0);
const OK: WidgetId = WidgetId::of("hint.ok", 0);

fn hint_tree() -> UiTree {
    let mut tree = UiTree::default();
    tree.screen(HINT, Place::screen(Anchor::Center), |n| {
        n.column(|n| {
            n.button(OK, "OK");
            n.rich(vec![
                Span::Text {
                    text: TextRef::Raw("Press ".into()),
                    color: None,
                },
                Span::Prompt(PromptControl::Confirm),
            ]);
        })
        .width(Size::Px(400));
    });
    tree
}

/// The prompt labels drawn (the `small` text), the items drawn before the rich text's first run, and the button's
/// rectangle, for `kind`.
fn drawn(kind: InputKind, prompts: &PromptTable) -> (Vec<String>, Vec<DrawItem>, String) {
    let env = UiEnv {
        last_input: kind,
        prompts: prompts.clone(),
        ..UiEnv::headless()
    };
    let tree = hint_tree();
    let strings = Strings::new(None, &env.locale);
    let theme = Theme::default();
    let view = UiView::new();
    let (out, warnings) = layout(&tree, &theme, &env, &strings, &view, None);
    assert!(warnings.is_empty(), "{warnings:?}");
    let mut list = DrawList::default();
    draw(&tree, &out, &theme, &env, &strings, &view, &mut list);
    let small = theme.text_px("small", env.text_scale);
    let items: Vec<DrawItem> = list.items().iter().map(|e| e.2.clone()).collect();
    let labels = items
        .iter()
        .filter_map(|item| match item {
            DrawItem::Text { text, px, .. } if *px == small => Some(text.clone()),
            _ => None,
        })
        .collect();
    let press = items
        .iter()
        .position(|i| matches!(i, DrawItem::Text { text, .. } if text == "Press "))
        .expect("the rich text");
    let button = format!("{:?}", out.rect(OK));
    (labels, items[..=press].to_vec(), button)
}

#[test]
fn prompts_in_rich_text_change_with_the_last_input_and_nothing_else() {
    let t = table(&default_map());
    let (keys, keys_before, keys_button) = drawn(InputKind::KeyboardMouse, &t);
    let (pad, pad_before, pad_button) = drawn(InputKind::Controller, &t);
    let (touch, touch_before, touch_button) = drawn(InputKind::Touch, &t);
    assert_eq!(keys, ["J"]);
    assert_eq!(pad, ["A"]);
    assert_eq!(touch, ["Tap"]);
    assert_eq!(keys_button, pad_button);
    assert_eq!(keys_button, touch_button);
    assert_eq!(keys_before, pad_before);
    assert_eq!(keys_before, touch_before);
    // The same table and kind draw the same list; another table changes the label.
    assert_eq!(
        drawn(InputKind::Controller, &t),
        (pad, pad_before, pad_button)
    );
    let (headless, ..) = drawn(InputKind::KeyboardMouse, &PromptTable::new());
    assert_eq!(headless, ["Enter"]);
}
