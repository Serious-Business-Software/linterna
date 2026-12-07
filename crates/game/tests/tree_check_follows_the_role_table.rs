//! Fixed rules 3, 6 and 7 on the tree: each rejection, the role table, `Set` canonicalization, scope, focus order
//! and the repaired focus and held slot.

use fixed::{Fx, WorldPos};
use game::widget::{Anchor, Axis, Place, Rejection, SliderRange, SlotContent};
use game::{
    Atlas, ConfigError, DrawList, Game, Inputs, SpriteId, StateHasher, TickCtx, UiAction, UiState,
    UiText, UiTree, View, WidgetId,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::json;

#[derive(Serialize, Deserialize, JsonSchema)]
struct NoConfig {}

#[derive(Clone, Default, Serialize)]
struct Setup {
    ui: UiState,
    modal: bool,
    second_modal: bool,
    capture: bool,
    #[serde(skip)]
    range: Option<SliderRange>,
}

static ATLAS: Atlas = Atlas {
    pages: &[],
    rects: &[],
    sprites: &[],
};

fn item(tags: u32) -> SlotContent {
    SlotContent {
        sprite: SpriteId::new(&ATLAS, 0),
        frame: 0,
        count: 1,
        tags,
    }
}

fn id(key: &str) -> WidgetId {
    WidgetId::of(key, 0)
}

const STEP: Fx = Fx(16384);

struct Board;

impl Game for Board {
    type Config = NoConfig;
    type State = Setup;
    const NAME: &'static str = "board";
    const TICK_RATE: u32 = 60;
    fn init(_config: &NoConfig, _seed: u32) -> Result<Setup, ConfigError> {
        Ok(Setup::default())
    }
    fn tick(_state: &mut Setup, _inputs: &Inputs, _ctx: &mut TickCtx) {}
    fn hash(_state: &Setup, _h: &mut StateHasher) {}
    fn draw(_state: &Setup, _out: &mut DrawList) {}
    fn view(_state: &Setup) -> View {
        View {
            center: WorldPos::default(),
            half_height: Fx::ONE,
        }
    }
    fn ui(s: &Setup, ui: &mut UiTree) {
        ui.begin(&s.ui);
        ui.screen(id("main"), Place::screen(Anchor::Center), |n| {
            n.button(id("plain"), "Plain").order(5);
            n.button(id("alt"), "Alt").alternate();
            n.button(id("off"), "Off").enabled(false);
            n.column(|n| {
                n.button(id("inside"), "Inside");
            })
            .enabled(false);
            n.toggle(id("toggle"), "T", false);
            let range = s.range.unwrap_or(SliderRange {
                min: Fx::ZERO,
                max: Fx::ONE,
                step: STEP,
            });
            n.slider(id("slider"), "S", Fx::ZERO, range);
            n.tabs(id("tabs"), &["a".into(), "b".into(), "c".into()], 0)
                .order(1);
            n.tabs(id("no_tabs"), &[], 0);
            n.slot(id("full"), Some(item(0b01)), 0b11).alternate();
            n.slot(id("empty"), None, 0b01);
            n.slot(id("picky"), None, 0b10);
            n.slot(id("other"), Some(item(0b10)), 0b01);
            n.text_field(id("name"), "", 4);
            n.scroll(id("scroll"), Axis::Vertical, |n| {
                n.label("text");
            });
            n.list(id("list"), |_| {});
            n.progress(Fx::ONE);
        });
        if s.modal {
            ui.modal(id("modal"), Place::screen(Anchor::Center), |n| {
                n.button(id("yes"), "Yes");
                n.button(id("no"), "No").order(0);
            });
        }
        if s.second_modal {
            ui.modal(id("top"), Place::screen(Anchor::Center), |n| {
                n.button(id("ok"), "Ok");
            });
        }
        ui.capture_navigation(s.capture);
    }
}

fn tree(s: &Setup) -> UiTree {
    UiTree::of::<Board>(s)
}

fn plain() -> UiTree {
    tree(&Setup::default())
}

fn text(field: &str, chunk: &str) -> UiAction {
    UiAction::Text {
        field: id(field),
        chunk: UiText::new(chunk).unwrap(),
        last: false,
    }
}

#[test]
fn an_empty_tree_rejects_everything() {
    let empty = UiTree::default();
    for action in [
        UiAction::Back,
        UiAction::Focus(id("plain")),
        UiAction::Set(id("x"), 1),
    ] {
        assert_eq!(empty.check(action), Err(Rejection::NoTree));
    }
}

#[test]
fn unknown_disabled_and_out_of_scope_widgets_are_rejected() {
    let t = plain();
    assert_eq!(
        t.check(UiAction::Activate(id("missing"))),
        Err(Rejection::Unknown)
    );
    assert_eq!(
        t.check(UiAction::Activate(id("off"))),
        Err(Rejection::Disabled)
    );
    assert_eq!(
        t.check(UiAction::Focus(id("inside"))),
        Err(Rejection::Disabled)
    );
    assert_eq!(t.check(UiAction::Back), Ok(UiAction::Back));
    let open = tree(&Setup {
        modal: true,
        ..Setup::default()
    });
    assert_eq!(open.scope(), Some(id("modal")));
    assert_eq!(
        open.check(UiAction::Activate(id("plain"))),
        Err(Rejection::OutOfScope)
    );
    assert_eq!(
        open.check(UiAction::Activate(id("yes"))),
        Ok(UiAction::Activate(id("yes")))
    );
    let both = tree(&Setup {
        modal: true,
        second_modal: true,
        ..Setup::default()
    });
    assert_eq!(both.scope(), Some(id("top")));
    assert_eq!(
        both.check(UiAction::Activate(id("yes"))),
        Err(Rejection::OutOfScope)
    );
    assert_eq!(
        both.check(UiAction::Activate(id("ok"))),
        Ok(UiAction::Activate(id("ok")))
    );
    assert_eq!(plain().scope(), None);
}

#[test]
fn each_role_takes_only_its_actions() {
    let t = plain();
    let yes = |a: UiAction| assert_eq!(t.check(a), Ok(a), "{a:?}");
    let no = |a: UiAction| assert_eq!(t.check(a), Err(Rejection::WrongRole), "{a:?}");
    for key in [
        "plain", "alt", "toggle", "slider", "tabs", "full", "empty", "name",
    ] {
        yes(UiAction::Focus(id(key)));
    }
    for key in ["plain", "alt", "toggle", "full", "empty", "name"] {
        yes(UiAction::Activate(id(key)));
    }
    for key in ["slider", "tabs"] {
        no(UiAction::Activate(id(key)));
    }
    yes(UiAction::Alternate(id("alt")));
    yes(UiAction::Alternate(id("full")));
    for key in ["plain", "empty", "toggle", "slider", "name"] {
        no(UiAction::Alternate(id(key)));
    }
    for key in ["plain", "full", "name"] {
        no(UiAction::Set(id(key), 1));
    }
    for key in ["scroll", "list", "main"] {
        no(UiAction::Focus(id(key)));
        no(UiAction::Activate(id(key)));
        no(UiAction::Set(id(key), 0));
    }
    no(text("plain", "x"));
    no(UiAction::Move {
        from: id("plain"),
        to: id("empty"),
    });
    no(UiAction::Move {
        from: id("full"),
        to: id("plain"),
    });
    yes(text("name", "abc"));
}

#[test]
fn moves_need_two_slots_content_and_a_matching_tag() {
    let t = plain();
    let mv = |from, to| {
        t.check(UiAction::Move {
            from: id(from),
            to: id(to),
        })
    };
    assert_eq!(mv("full", "full"), Err(Rejection::SameSlot));
    assert_eq!(mv("empty", "full"), Err(Rejection::Empty));
    assert_eq!(mv("full", "picky"), Err(Rejection::NotAccepted));
    assert_eq!(
        mv("other", "picky"),
        Ok(UiAction::Move {
            from: id("other"),
            to: id("picky")
        })
    );
    assert_eq!(
        mv("full", "empty"),
        Ok(UiAction::Move {
            from: id("full"),
            to: id("empty")
        })
    );
    assert_eq!(mv("full", "missing"), Err(Rejection::Unknown));
}

#[test]
fn set_values_are_made_canonical() {
    let t = plain();
    let set = |key: &str, v: i32| t.check(UiAction::Set(id(key), v));
    assert_eq!(set("toggle", 7), Ok(UiAction::Set(id("toggle"), 1)));
    assert_eq!(set("toggle", -1), Ok(UiAction::Set(id("toggle"), 1)));
    assert_eq!(set("toggle", 0), Ok(UiAction::Set(id("toggle"), 0)));
    let slider = |v: i32| {
        set("slider", v).map(|a| match a {
            UiAction::Set(_, v) => v,
            _ => unreachable!(),
        })
    };
    assert_eq!(slider(8191), Ok(0), "just under half a step rounds down");
    assert_eq!(slider(8192), Ok(16384), "half a step rounds up");
    assert_eq!(slider(24576), Ok(32768));
    assert_eq!(slider(-5), Ok(0));
    assert_eq!(slider(i32::MAX), Ok(65536));
    assert_eq!(slider(i32::MIN), Ok(0));
    assert_eq!(set("tabs", 9), Ok(UiAction::Set(id("tabs"), 2)));
    assert_eq!(set("tabs", -3), Ok(UiAction::Set(id("tabs"), 0)));
    assert_eq!(set("no_tabs", 0), Err(Rejection::BadValue));
}

#[test]
fn bad_slider_ranges_are_bad_values_and_snapping_stays_in_range() {
    let check = |range: SliderRange, v: i32| {
        tree(&Setup {
            range: Some(range),
            ..Setup::default()
        })
        .check(UiAction::Set(id("slider"), v))
    };
    let reversed = SliderRange {
        min: Fx::ONE,
        max: Fx::ZERO,
        step: STEP,
    };
    assert_eq!(check(reversed, 0), Err(Rejection::BadValue));
    let flat = SliderRange {
        min: Fx::ZERO,
        max: Fx::ONE,
        step: Fx::ZERO,
    };
    assert_eq!(check(flat, 0), Err(Rejection::BadValue));
    let negative = SliderRange {
        min: Fx::ZERO,
        max: Fx::ONE,
        step: Fx(-1),
    };
    assert_eq!(check(negative, 0), Err(Rejection::BadValue));
    let uneven = SliderRange {
        min: Fx::from_int(-1),
        max: Fx::from_int(9),
        step: Fx::from_int(4),
    };
    assert_eq!(
        check(uneven, Fx::from_int(9).raw()),
        Ok(UiAction::Set(id("slider"), Fx::from_int(7).raw()))
    );
    assert_eq!(
        check(uneven, Fx::from_int(1).raw()),
        Ok(UiAction::Set(id("slider"), Fx::from_int(3).raw()))
    );
    let wide = SliderRange {
        min: Fx(i32::MIN),
        max: Fx(i32::MAX),
        step: Fx(1 << 30),
    };
    assert_eq!(
        check(wide, i32::MAX),
        Ok(UiAction::Set(id("slider"), 1 << 30))
    );
}

#[test]
fn text_beyond_the_field_is_a_bad_value() {
    let pending = |text: &str, field: &str| -> UiState {
        serde_json::from_value(json!({"focus": null, "held": null, "text": [id(field), text]}))
            .unwrap()
    };
    let with = |state: UiState| {
        tree(&Setup {
            ui: state,
            ..Setup::default()
        })
    };
    assert_eq!(
        with(pending("abc", "name")).check(text("name", "d")),
        Ok(text("name", "d"))
    );
    assert_eq!(
        with(pending("abcd", "name")).check(text("name", "e")),
        Err(Rejection::BadValue)
    );
    assert_eq!(
        with(pending("abcd", "plain")).check(text("name", "e")),
        Ok(text("name", "e"))
    );
}

#[test]
fn focus_order_is_by_order_then_tree_order_in_scope() {
    let ids = |keys: &[&str]| keys.iter().map(|k| id(k)).collect::<Vec<_>>();
    assert_eq!(
        plain().focus_order(),
        ids(&[
            "tabs", "plain", "alt", "toggle", "slider", "no_tabs", "full", "empty", "picky",
            "other", "name"
        ])
    );
    let open = tree(&Setup {
        modal: true,
        ..Setup::default()
    });
    assert_eq!(open.focus_order(), ids(&["no", "yes"]));
}

#[test]
fn focus_and_held_are_repaired_from_the_declared_state() {
    let state = |focus: Option<&str>, held: Option<&str>| -> UiState {
        serde_json::from_value(json!({"focus": focus.map(id), "held": held.map(id), "text": null}))
            .unwrap()
    };
    let with = |ui: UiState, modal: bool, capture: bool| {
        tree(&Setup {
            ui,
            modal,
            capture,
            ..Setup::default()
        })
    };
    assert_eq!(
        with(state(Some("alt"), None), false, false).focus(),
        Some(id("alt"))
    );
    assert_eq!(with(state(Some("off"), None), false, false).focus(), None);
    assert_eq!(
        with(state(None, None), false, true).focus(),
        Some(id("tabs"))
    );
    assert_eq!(
        with(state(Some("off"), None), false, true).focus(),
        Some(id("tabs"))
    );
    assert_eq!(
        with(state(Some("alt"), None), true, false).focus(),
        Some(id("no"))
    );
    assert_eq!(with(state(None, None), true, false).focus(), Some(id("no")));
    assert_eq!(
        with(state(None, Some("full")), false, false).held(),
        Some(id("full"))
    );
    assert_eq!(with(state(None, Some("empty")), false, false).held(), None);
    assert_eq!(with(state(None, Some("plain")), false, false).held(), None);
    assert_eq!(with(state(None, Some("gone")), false, false).held(), None);
}
