use game::a11y::{A11yRole, Politeness};
use game::{UiTree, WidgetId};
use ui::a11y::{A11yAction, A11yId, A11yNode, A11yState, A11yTree};
use ui::{Strings, Theme, UiEnv, UiRect, UiView, layout};
use web::a11y::{AriaMirror, AriaOp, DomEvent, MirrorTag, translate_dom_event};
use web::runs;

fn base_tree(tag: &str) -> A11yTree {
    let mut env = UiEnv::headless();
    env.locale = serde_json::from_str(&format!("\"{tag}\"")).unwrap();
    let strings = Strings::new(None, &env.locale);
    let view = UiView::new();
    let ui_tree = UiTree::default();
    let (laid, _) = layout(&ui_tree, &Theme::default(), &env, &strings, &view, None);
    A11yTree::build(&ui_tree, &laid, &env, &strings, &view, None, &[])
}

fn node(id: A11yId, role: A11yRole, name: &str) -> A11yNode {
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
fn diff_emits_native_tags_rtl_modal_and_distinct_live_nodes() {
    let mut mirror = AriaMirror::new();
    let btn_id = A11yId::widget(WidgetId::of("go", 0));
    let chk_id = A11yId::widget(WidgetId::of("mute", 0));
    let rng_id = A11yId::widget(WidgetId::of("vol", 0));
    let txt_id = A11yId::widget(WidgetId::of("name", 0));
    let dlg_id = A11yId::widget(WidgetId::of("dlg", 0));
    let l1 = A11yId::announcement(1);
    let l2 = A11yId::announcement(2);
    let l3 = A11yId::announcement(3);

    let mut dlg = node(dlg_id, A11yRole::Dialog, "Settings");
    dlg.state.modal = true;
    dlg.children = vec![btn_id, chk_id, rng_id, txt_id];

    let mut btn = node(btn_id, A11yRole::Button, "Play");
    btn.bounds = Some(UiRect::px(100, 200, 300, 100));
    let mut chk = node(chk_id, A11yRole::CheckBox, "Mute");
    chk.state.checked = Some(true);
    let mut rng = node(rng_id, A11yRole::Slider, "Vol");
    rng.numeric_value = Some(0.5);
    rng.numeric_min = Some(0.0);
    rng.numeric_max = Some(1.0);
    rng.numeric_step = Some(0.25);
    let txt = node(txt_id, A11yRole::TextInput, "Name");

    let mut p1 = node(l1, A11yRole::Status, "Door unlocked");
    p1.live = Some(Politeness::Polite);
    let mut p2 = node(l2, A11yRole::Status, "Door unlocked");
    p2.live = Some(Politeness::Polite);
    let mut a1 = node(l3, A11yRole::Alert, "Health low");
    a1.live = Some(Politeness::Assertive);

    let mut tree = base_tree("ar");
    tree.focus = btn_id;
    tree.nodes = vec![
        node(A11yId::ROOT, A11yRole::Window, "Game"),
        dlg,
        btn,
        chk,
        rng,
        txt,
        p1,
        p2,
        a1,
    ];
    let ops = mirror.diff(&tree, [10.0, 20.0, 640.0, 360.0], [1280, 720]);
    assert!(ops.contains(&AriaOp::SetRootMeta {
        lang: "ar".into(),
        dir: "rtl",
    }));
    assert!(ops.iter().any(|op| matches!(
        op,
        AriaOp::Create(s) if s.id == dlg_id && s.attrs.iter().any(|(k, v)| *k == "aria-modal" && v == "true")
    )));
    assert!(ops.iter().any(|op| matches!(
        op,
        AriaOp::Create(s) if s.id == btn_id && s.tag == MirrorTag::Button && s.rect == Some([60.0, 120.0, 150.0, 50.0])
    )));
    assert!(ops.iter().any(
        |op| matches!(op, AriaOp::Create(s) if s.id == chk_id && s.tag == MirrorTag::InputCheckbox)
    ));
    assert!(ops.iter().any(
        |op| matches!(op, AriaOp::Create(s) if s.id == rng_id && s.tag == MirrorTag::InputRange)
    ));
    assert!(ops.iter().any(
        |op| matches!(op, AriaOp::Create(s) if s.id == txt_id && s.tag == MirrorTag::InputText)
    ));
    assert!(ops.contains(&AriaOp::AddLive {
        region: Politeness::Polite,
        id: l1,
        text: "Door unlocked".into(),
    }));
    assert!(ops.contains(&AriaOp::AddLive {
        region: Politeness::Polite,
        id: l2,
        text: "Door unlocked".into(),
    }));
    assert!(ops.contains(&AriaOp::AddLive {
        region: Politeness::Assertive,
        id: l3,
        text: "Health low".into(),
    }));
    assert!(ops.contains(&AriaOp::Focus(btn_id)));

    // Second identical diff emits zero ops.
    assert!(
        mirror
            .diff(&tree, [10.0, 20.0, 640.0, 360.0], [1280, 720])
            .is_empty()
    );

    // Removing live entry l1 emits RemoveLive only for l1.
    tree.nodes.retain(|n| n.id != l1);
    let ops2 = mirror.diff(&tree, [10.0, 20.0, 640.0, 360.0], [1280, 720]);
    assert_eq!(
        ops2,
        vec![AriaOp::RemoveLive {
            region: Politeness::Polite,
            id: l1,
        }]
    );

    // Clear removes remaining nodes and live entries.
    assert!(!mirror.clear().is_empty());
}

#[test]
fn translates_dom_events_ignores_ime_and_keeps_mirror_focus_running() {
    let mut tab = node(A11yId::tab(WidgetId::of("t", 0), 1), A11yRole::Tab, "Video");
    tab.tab_index = Some(1);
    assert_eq!(
        translate_dom_event(&tab, &DomEvent::Click),
        Some(A11yAction::SelectTab(1))
    );
    assert_eq!(
        translate_dom_event(
            &tab,
            &DomEvent::Key {
                key: "Enter",
                composing: true
            }
        ),
        None
    );

    let txt = node(
        A11yId::widget(WidgetId::of("name", 0)),
        A11yRole::TextInput,
        "Name",
    );
    assert_eq!(
        translate_dom_event(
            &txt,
            &DomEvent::Input {
                text: "pre".into(),
                composing: true
            }
        ),
        None
    );
    assert_eq!(
        translate_dom_event(
            &txt,
            &DomEvent::Input {
                text: "Ada".into(),
                composing: false
            }
        ),
        Some(A11yAction::SetText("Ada".into()))
    );

    let rng = node(
        A11yId::widget(WidgetId::of("vol", 0)),
        A11yRole::Slider,
        "Vol",
    );
    assert_eq!(
        translate_dom_event(&rng, &DomEvent::RangeChange { value: 0.5 }),
        Some(A11yAction::SetValue(32_768))
    );
    assert_eq!(
        translate_dom_event(&rng, &DomEvent::RangeChange { value: f64::NAN }),
        None
    );

    let chk = node(
        A11yId::widget(WidgetId::of("mute", 0)),
        A11yRole::CheckBox,
        "Mute",
    );
    assert_eq!(
        translate_dom_event(&chk, &DomEvent::CheckboxChange { checked: true }),
        Some(A11yAction::SetValue(1))
    );

    // Mirror focus keeps attended simulation ticks running.
    let (focused, mirror_focused) = (false, true);
    assert!(runs(true, focused || mirror_focused));
    let (focused, mirror_focused) = (false, false);
    assert!(!runs(true, focused || mirror_focused));
}
