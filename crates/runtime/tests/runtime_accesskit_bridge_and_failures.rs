#![cfg(all(feature = "screen-reader", not(target_arch = "wasm32")))]

use accesskit::{Action, ActionData, ActionRequest, Live, NodeId, Role, TreeId};
use game::a11y::{A11yRole, Politeness};
use game::{UiDir, UiTree, WidgetId};
use runtime::a11y::{map_action_request, minimal_tree_update, to_tree_update};
use ui::a11y::{A11yAction, A11yId, A11yNode, A11yState, A11yTree};
use ui::{Strings, Theme, UiEnv, UiRect, UiView, layout};

fn base_tree() -> A11yTree {
    let env = UiEnv::headless();
    let strings = Strings::new(None, &env.locale);
    let view = UiView::new();
    let ui_tree = UiTree::default();
    let (laid, _) = layout(&ui_tree, &Theme::default(), &env, &strings, &view, None);
    A11yTree::build(&ui_tree, &laid, &env, &strings, &view, None, &[])
}

fn sample_node(id: A11yId, role: A11yRole, name: &str) -> A11yNode {
    A11yNode {
        id,
        widget: None,
        tab_index: None,
        role,
        name: name.into(),
        value: None,
        numeric_value: None,
        numeric_min: None,
        numeric_max: None,
        numeric_step: None,
        description: None,
        bounds: None,
        clip: None,
        state: A11yState::default(),
        actions: Vec::new(),
        children: Vec::new(),
        live: None,
    }
}

#[test]
fn converts_tree_with_invariants_bounds_and_live_labels() {
    let btn_id = A11yId::widget(WidgetId::of("play", 0));
    let live_id = A11yId::announcement(1);
    let mut root = sample_node(A11yId::ROOT, A11yRole::Window, "Game");
    root.children = vec![btn_id, live_id];

    let mut btn = sample_node(btn_id, A11yRole::Button, "Play");
    btn.widget = Some(WidgetId::of("play", 0));
    btn.bounds = Some(UiRect::px(10, 20, 100, 40));
    btn.actions = vec![A11yAction::Focus, A11yAction::Activate];
    btn.state.focused = true;

    let mut live = sample_node(live_id, A11yRole::Status, "Door unlocked");
    live.live = Some(Politeness::Polite);

    let mut tree = base_tree();
    tree.focus = A11yId::announcement(999);
    tree.nodes = vec![root, btn, live];
    tree.focus_order = vec![btn_id];

    let update = to_tree_update(&tree, ([5.0, 10.0], [2.0, 2.0]));
    assert_eq!(update.focus, NodeId(A11yId::ROOT.0));
    assert_eq!(update.nodes.len(), 3);
    let (_, ak_btn) = update
        .nodes
        .iter()
        .find(|(id, _)| *id == NodeId(btn_id.0))
        .unwrap();
    assert_eq!(ak_btn.role(), Role::Button);
    assert_eq!(ak_btn.label(), Some("Play"));
    assert!(ak_btn.supports_action(Action::Click));
    let b = ak_btn.bounds().unwrap();
    assert_eq!((b.x0, b.y0, b.x1, b.y1), (25.0, 50.0, 225.0, 130.0));

    let (_, ak_live) = update
        .nodes
        .iter()
        .find(|(id, _)| *id == NodeId(live_id.0))
        .unwrap();
    assert_eq!(ak_live.live(), Some(Live::Polite));
    assert_eq!(ak_live.label(), Some("Door unlocked"));

    let mut empty = base_tree();
    empty.nodes.clear();
    empty.focus_order.clear();
    let eu = to_tree_update(&empty, ([0.0, 0.0], [1.0, 1.0]));
    assert_eq!(eu, minimal_tree_update());
}

#[test]
fn maps_action_requests_including_tabs_numeric_and_collapse() {
    let tab_id = A11yId::tab(WidgetId::of("tabs", 0), 2);
    let mut tab = sample_node(tab_id, A11yRole::Tab, "Audio");
    tab.widget = Some(WidgetId::of("tabs", 0));
    tab.tab_index = Some(2);

    let req = |action, data| ActionRequest {
        action,
        target_tree: TreeId::ROOT,
        target_node: NodeId(tab_id.0),
        data,
    };
    assert_eq!(
        map_action_request(&req(Action::Click, None), &tab),
        Some(A11yAction::SelectTab(2))
    );
    assert_eq!(
        map_action_request(&req(Action::Collapse, None), &tab),
        Some(A11yAction::Dismiss)
    );
    assert_eq!(
        map_action_request(&req(Action::ShowContextMenu, None), &tab),
        Some(A11yAction::Alternate)
    );
    assert_eq!(
        map_action_request(&req(Action::ScrollUp, None), &tab),
        Some(A11yAction::Scroll(UiDir::Up))
    );
    assert_eq!(
        map_action_request(
            &req(Action::SetValue, Some(ActionData::NumericValue(1.5))),
            &tab
        ),
        Some(A11yAction::SetValue(98_304))
    );
    assert_eq!(
        map_action_request(
            &req(Action::SetValue, Some(ActionData::NumericValue(f64::NAN))),
            &tab
        ),
        None
    );
    assert_eq!(
        map_action_request(
            &req(Action::SetValue, Some(ActionData::Value("Ada".into()))),
            &tab
        ),
        Some(A11yAction::SetText("Ada".into()))
    );
}
