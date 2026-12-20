use game::WidgetId;
use game::a11y::{A11yRole, Politeness};
use locale::{Args, Catalog, Locale};
use ui::a11y::{A11yAction, A11yId, A11yNode, A11yState, A11yTree};
use ui::{Strings, UiRect};

#[test]
fn a11y_ids_are_namespaced_nonzero_and_stable() {
    let w = WidgetId::of("menu.play", 0);
    let root = A11yId::ROOT;
    let wi = A11yId::widget(w);
    let u0 = A11yId::unnamed(root, 2, 0);
    let u1 = A11yId::unnamed(root, 2, 1);
    let t0 = A11yId::tab(w, 0);
    let t1 = A11yId::tab(w, 1);
    let a0 = A11yId::announcement(0);
    let a1 = A11yId::announcement(1);

    let all = [root, wi, u0, u1, t0, t1, a0, a1];
    for id in all {
        assert_ne!(id.0, 0);
    }
    for i in 0..all.len() {
        for j in (i + 1)..all.len() {
            assert_ne!(all[i], all[j], "collision at {i} vs {j}");
        }
    }
    // Path-based id depends only on (parent, role, ordinal), never on tree index.
    assert_eq!(u0, A11yId::unnamed(root, 2, 0));
    assert_ne!(A11yId::unnamed(root, 3, 0), u0);
    assert_eq!(a0, A11yId::announcement(1u64 << 48));
}

#[test]
fn a11y_tree_describe_and_lookup_work_stably() {
    let btn_id = A11yId::widget(WidgetId::of("ok", 0));
    let tree = A11yTree {
        root: A11yId::ROOT,
        focus: btn_id,
        locale: "en".into(),
        direction: locale::Direction::Ltr,
        nodes: vec![
            A11yNode {
                id: A11yId::ROOT,
                widget: None,
                tab_index: None,
                role: A11yRole::Window,
                name: "Game".into(),
                value: None,
                numeric_value: None,
                numeric_min: None,
                numeric_max: None,
                numeric_step: None,
                description: None,
                bounds: Some(UiRect::px(0, 0, 1280, 720)),
                clip: None,
                state: A11yState::default(),
                actions: vec![],
                children: vec![btn_id],
                live: None,
            },
            A11yNode {
                id: btn_id,
                widget: Some(WidgetId::of("ok", 0)),
                tab_index: None,
                role: A11yRole::Button,
                name: "OK".into(),
                value: None,
                numeric_value: None,
                numeric_min: None,
                numeric_max: None,
                numeric_step: None,
                description: Some("Confirm".into()),
                bounds: Some(UiRect::px(10, 20, 100, 48)),
                clip: None,
                state: A11yState {
                    focused: true,
                    ..A11yState::default()
                },
                actions: vec![A11yAction::Focus, A11yAction::Activate],
                children: vec![],
                live: Some(Politeness::Polite),
            },
        ],
        focus_order: vec![btn_id],
    };

    assert_eq!(tree.node(btn_id).unwrap().name, "OK");
    assert_eq!(tree.node(A11yId::announcement(99)), None);
    assert_eq!(tree.focus_order(), &[btn_id]);
    let text = tree.describe();
    assert!(text.contains("locale=en dir=ltr"), "{text}");
    assert!(text.contains("button"), "{text}");
    assert!(text.contains("\"OK\""), "{text}");
    assert!(text.contains("focused"), "{text}");
    assert!(text.contains("desc=\"Confirm\""), "{text}");
    assert!(text.contains("live=polite"), "{text}");
    assert!(text.contains("actions=[focus,activate]"), "{text}");
    assert_eq!(text, tree.describe());
}

#[test]
fn strings_optional_resolves_without_recording_missing_keys() {
    let en = Locale::parse("en").unwrap();
    let mut catalog = Catalog::new(en.clone());
    catalog
        .load(en.clone(), "en.json", r#"{"hello": "Hi {name}"}"#)
        .unwrap();
    let strings = Strings::new(Some(&catalog), &en);
    let mut args = Args::new();
    args.insert("name", "Ada");

    assert_eq!(strings.optional("hello", &args), Some("Hi Ada".into()));
    assert_eq!(strings.optional("absent.key", &Args::new()), None);
    assert!(strings.missing().is_empty());
    assert!(strings.warnings().is_empty());
    assert_eq!(strings.optional("hello", &Args::new()), None);
    assert_eq!(strings.errors(), ["hello"]);
    assert!(strings.warnings().is_empty());
}
