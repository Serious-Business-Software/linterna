//! UI conformance test 3 (structure and limits): a tree is a pure function of the state; duplicate ids, too many
//! widgets and nesting beyond 32 levels drop in tree order with one warning each; modifiers chain.

use fixed::{Fx, WorldPos};
use game::widget::{
    Anchor, Justify, MAX_DEPTH, MAX_WIDGETS, Node, Place, Size, SliderRange, TreeWarning, t,
};
use game::{
    ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, UiDir, UiTree, View, WidgetId,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, JsonSchema)]
struct NoConfig {}

#[derive(Clone, Copy, Serialize)]
enum Shape {
    Many(u32),
    Deep(u32),
    Twins,
    Values,
    Hints,
}

struct Shapes;

const ROOT: WidgetId = WidgetId::of("root", 0);
const TWIN: WidgetId = WidgetId::of("twin", 0);
const INNER: WidgetId = WidgetId::of("twin.inner", 0);
const OTHER: WidgetId = WidgetId::of("other", 0);

fn nest(n: &mut Node, left: u32) {
    if left > 0 {
        n.column(|n| nest(n, left - 1));
    }
}

impl Game for Shapes {
    type Config = NoConfig;
    type State = Shape;
    const NAME: &'static str = "shapes";
    const TICK_RATE: u32 = 60;
    fn init(_config: &NoConfig, _seed: u32) -> Result<Shape, ConfigError> {
        Ok(Shape::Twins)
    }
    fn tick(_state: &mut Shape, _inputs: &Inputs, _ctx: &mut TickCtx) {}
    fn hash(_state: &Shape, _h: &mut StateHasher) {}
    fn draw(_state: &Shape, _out: &mut DrawList) {}
    fn view(_state: &Shape) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::ONE,
        }
    }
    fn ui(state: &Shape, ui: &mut UiTree) {
        let state = *state;
        ui.screen(ROOT, Place::screen(Anchor::TopLeft), |n| match state {
            Shape::Many(count) => {
                for i in 0..count {
                    n.button(WidgetId::of("many", i), "x");
                }
            }
            Shape::Deep(levels) => nest(n, levels),
            Shape::Twins => {
                n.button(TWIN, t("first")).order(1);
                n.list(TWIN, |n| {
                    n.button(INNER, "never declared");
                })
                .order(9);
                n.button(TWIN, t("third"));
                n.button(OTHER, "after");
            }
            Shape::Values => {
                let bad = SliderRange {
                    min: Fx::ONE,
                    max: Fx::ZERO,
                    step: Fx::ONE,
                };
                n.slider(WidgetId::of("bad.range", 0), "r", Fx::ZERO, bad);
                let ok = SliderRange {
                    min: Fx::ZERO,
                    max: Fx::ONE,
                    step: Fx(0),
                };
                n.slider(WidgetId::of("bad.step", 0), "s", Fx::ZERO, ok);
                let ok = SliderRange {
                    min: Fx::ZERO,
                    max: Fx::ONE,
                    step: Fx(16384),
                };
                n.slider(WidgetId::of("bad.value", 0), "v", Fx::from_int(2), ok);
                n.tabs(WidgetId::of("bad.tabs", 0), &[t("a"), t("b")], 5);
                n.text_field(WidgetId::of("bad.bytes", 0), "", 0);
                n.text_field(WidgetId::of("bad.text", 0), "too long", 3);
                n.text_field(WidgetId::of("good", 0), "fine", 128);
            }
            Shape::Hints => {
                n.button(TWIN, "hinted")
                    .tooltip(t("tip"))
                    .nav(UiDir::Down, OTHER)
                    .nav(UiDir::Left, ROOT)
                    .wrap()
                    .class("menu")
                    .width(Size::Fill(2))
                    .height(Size::Px(40))
                    .min(10, 20)
                    .max(300, 60)
                    .padding([1, 2, 3, 4])
                    .gap(6)
                    .justify(Justify::SpaceBetween)
                    .align(Anchor::BottomRight)
                    .max_lines(2)
                    .alternate()
                    .enabled(false)
                    .selected(true)
                    .order(3);
            }
        });
    }
}

fn tree(shape: Shape) -> UiTree {
    UiTree::of::<Shapes>(&shape)
}

#[test]
fn the_same_state_gives_the_same_tree() {
    for shape in [
        Shape::Many(10),
        Shape::Deep(5),
        Shape::Twins,
        Shape::Values,
        Shape::Hints,
    ] {
        assert_eq!(tree(shape), tree(shape));
        assert_eq!(tree(shape).warnings(), tree(shape).warnings());
    }
}

#[test]
fn a_repeated_id_keeps_the_first_widget_and_drops_the_rest_with_one_warning() {
    let tree = tree(Shape::Twins);
    let labels: Vec<_> = tree.widgets().iter().map(|w| w.label.clone()).collect();
    assert_eq!(
        labels.len(),
        3,
        "the root, the first twin and the other button"
    );
    assert_eq!(labels[1], Some(t("first")));
    assert_eq!(
        tree.get(TWIN).unwrap().order,
        Some(1),
        "the dropped list's modifier did nothing"
    );
    assert!(
        tree.get(INNER).is_none(),
        "a dropped container's children are left out"
    );
    assert_eq!(tree.index(OTHER), Some(2));
    assert_eq!(
        tree.warnings(),
        [TreeWarning::DuplicateId { id: TWIN, key: "" }]
    );
}

#[test]
fn widgets_past_the_limit_are_left_out_in_tree_order() {
    let tree = tree(Shape::Many(5000));
    assert_eq!(tree.widgets().len(), MAX_WIDGETS);
    assert_eq!(MAX_WIDGETS, 4096);
    assert!(tree.get(WidgetId::of("many", 4094)).is_some());
    assert!(tree.get(WidgetId::of("many", 4095)).is_none());
    assert_eq!(tree.warnings(), [TreeWarning::TooMany]);
    assert!(self::tree(Shape::Many(4095)).warnings().is_empty());
}

#[test]
fn nesting_past_32_levels_is_left_out() {
    assert_eq!(MAX_DEPTH, 32);
    let fits = tree(Shape::Deep(31));
    assert_eq!(fits.widgets().len(), 32);
    assert!(fits.warnings().is_empty());
    let deep = tree(Shape::Deep(40));
    assert_eq!(deep.widgets().len(), 32);
    assert_eq!(deep.warnings(), [TreeWarning::TooDeep]);
}

#[test]
fn values_outside_their_rules_warn_by_field() {
    let tree = tree(Shape::Values);
    let named: Vec<(WidgetId, &str)> = tree
        .warnings()
        .iter()
        .map(|w| match w {
            TreeWarning::BadValue { id, field } => (*id, *field),
            other => panic!("{other:?}"),
        })
        .collect();
    let expected = [
        ("bad.range", "range"),
        ("bad.step", "range"),
        ("bad.value", "value"),
        ("bad.tabs", "value"),
        ("bad.bytes", "max_bytes"),
        ("bad.text", "text"),
    ];
    assert_eq!(named, expected.map(|(k, f)| (WidgetId::of(k, 0), f)));
    assert_eq!(tree.get(WidgetId::of("bad.tabs", 0)).unwrap().value, 1);
    assert_eq!(tree.get(WidgetId::of("bad.bytes", 0)).unwrap().max_bytes, 1);
    assert_eq!(
        tree.get(WidgetId::of("bad.text", 0))
            .unwrap()
            .text
            .as_deref(),
        Some("too long")
    );
}

#[test]
fn modifiers_chain_on_a_declared_widget() {
    let tree = tree(Shape::Hints);
    let w = tree.get(TWIN).unwrap();
    assert_eq!(w.tooltip, Some(t("tip")));
    assert_eq!(w.nav, [None, Some(OTHER), Some(ROOT), None]);
    assert!(w.wrap && w.alternate && !w.enabled && w.selected);
    assert_eq!(w.class, Some("menu"));
    assert_eq!((w.width, w.height), (Size::Fill(2), Size::Px(40)));
    assert_eq!(
        (w.min, w.max, w.padding, w.gap),
        ([10, 20], [300, 60], [1, 2, 3, 4], 6)
    );
    assert_eq!(
        (w.justify, w.align, w.max_lines, w.order),
        (Justify::SpaceBetween, Anchor::BottomRight, 2, Some(3))
    );
}
