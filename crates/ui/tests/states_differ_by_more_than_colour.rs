//! Conformance test 21 of the UI toolkit contract (Fixed rule 16): in both default themes, each pair of a widget's
//! states (normal and focused, on and off, selected and not, enabled and disabled) draws lists that differ in at
//! least one item's geometry, sprite frame or text, not only in colour (the Structural class).

mod support;

use fixed::Fx;
use game::widget::{Anchor, Node, Place, SliderRange, SlotContent};
use game::{Color, DrawItem, DrawList, Rgba, UiState, UiTree, WidgetId};
use support::sprite;
use ui::{Contrast, Strings, Theme, UiEnv, UiView, draw, layout};

const SCREEN: WidgetId = WidgetId::of("states", 0);
const ID: WidgetId = WidgetId::of("states.widget", 0);

/// How a widget is declared and how it is put in a state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Button,
    Toggle,
    Slider,
    Tabs,
    Slot,
    Field,
    Label,
}

#[derive(Clone, Copy, Debug, Default)]
struct Look {
    focused: bool,
    on: bool,
    selected: bool,
    held: bool,
    disabled: bool,
}

fn declare(n: &mut Node, kind: Kind, look: Look) {
    let range = SliderRange {
        min: Fx::ZERO,
        max: Fx::ONE,
        step: Fx(8192),
    };
    let item = SlotContent {
        sprite: sprite("sword"),
        frame: 0,
        count: 2,
        tags: 1,
    };
    let mut d = match kind {
        Kind::Button => n.button(ID, "Play"),
        Kind::Toggle => n.toggle(ID, "Mute", look.on),
        Kind::Slider => n.slider(ID, "Volume", Fx(32768), range),
        Kind::Tabs => n.tabs(ID, &["Sound".into(), "Video".into()], 0),
        Kind::Slot => n.slot(ID, Some(item), 1),
        Kind::Field => n.text_field(ID, "Ada", 16),
        Kind::Label => n.label("Hello"),
    };
    d.enabled(!look.disabled).selected(look.selected);
}

fn tree(kind: Kind, look: Look) -> UiTree {
    let json = serde_json::json!({
        "focus": look.focused.then_some(ID),
        "held": look.held.then_some(ID),
        "text": null,
    });
    let state: UiState = serde_json::from_value(json).unwrap();
    let mut tree = UiTree::default();
    tree.begin(&state);
    tree.screen(SCREEN, Place::screen(Anchor::Center), |n| {
        n.column(|n| declare(n, kind, look)).padding([8, 8, 8, 8]);
    });
    tree
}

/// The list with every colour taken out.
fn structure(kind: Kind, look: Look, contrast: Contrast) -> Vec<DrawItem> {
    let tree = tree(kind, look);
    let env = UiEnv {
        contrast,
        ..UiEnv::headless()
    };
    let strings = Strings::new(None, &env.locale);
    let (theme, view) = (Theme::default(), UiView::new());
    let (out, _) = layout(&tree, &theme, &env, &strings, &view, None);
    let mut list = DrawList::default();
    draw(&tree, &out, &theme, &env, &strings, &view, &mut list);
    let plain = Rgba::new(0, 0, 0, 0);
    list.items()
        .iter()
        .map(|(_, _, item)| {
            let mut item = item.clone();
            match &mut item {
                DrawItem::Fill { color, .. } => *color = plain,
                DrawItem::Text { color, .. } | DrawItem::Sprite { tint: color, .. } => {
                    *color = Color::White
                }
                DrawItem::SpriteRect { tint, .. } => *tint = Color::White,
                _ => {}
            }
            item
        })
        .collect()
}

#[test]
fn every_state_pair_differs_by_more_than_colour() {
    let base = Look::default();
    let interactive = [
        Kind::Button,
        Kind::Toggle,
        Kind::Slider,
        Kind::Tabs,
        Kind::Slot,
        Kind::Field,
    ];
    let mut pairs: Vec<(Kind, &str, Look)> = Vec::new();
    for kind in interactive {
        pairs.push((
            kind,
            "focused",
            Look {
                focused: true,
                ..base
            },
        ));
        pairs.push((
            kind,
            "disabled",
            Look {
                disabled: true,
                ..base
            },
        ));
        pairs.push((
            kind,
            "selected",
            Look {
                selected: true,
                ..base
            },
        ));
    }
    pairs.push((Kind::Toggle, "on", Look { on: true, ..base }));
    pairs.push((Kind::Slot, "held", Look { held: true, ..base }));
    pairs.push((
        Kind::Label,
        "selected",
        Look {
            selected: true,
            ..base
        },
    ));
    let mut same = Vec::new();
    for contrast in [Contrast::Normal, Contrast::High] {
        for &(kind, name, look) in &pairs {
            if structure(kind, base, contrast) == structure(kind, look, contrast) {
                same.push(format!("{kind:?} {name} ({contrast:?})"));
            }
        }
    }
    assert!(same.is_empty(), "differ only in colour: {same:?}");
}

#[test]
fn the_comparison_ignores_colour_alone() {
    // Two contrasts of one state differ only in colour, so they are structurally equal.
    for kind in [Kind::Button, Kind::Slot, Kind::Label] {
        let look = Look::default();
        assert_eq!(
            structure(kind, look, Contrast::Normal),
            structure(kind, look, Contrast::High),
            "{kind:?}"
        );
    }
}
