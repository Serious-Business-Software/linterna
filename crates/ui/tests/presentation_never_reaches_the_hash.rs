//! Conformance test 9 of the UI toolkit contract (Fixed rule 1): the same recorded actions give the same hashes
//! and events however the host presents the UI. Each run lays out, describes and resolves the strings of the
//! fixture's tree before every tick under a different text scale, contrast, locale, safe area, theme or view;
//! none of it reaches the session. (The input kind joins when U-4 brings it.)

mod support;

use fixed::{Fx, StateHash};
use game::session::Session;
use game::{Game, Inputs, UiAction, UiText, UiTree};
use locale::{Catalog, Locale};
use support::*;
use ui::{Contrast, Insets, Strings, TextScale, Theme, UiEnv, UiView, describe_ui, layout};

fn tag(s: &str) -> Locale {
    Locale::parse(s).unwrap()
}

fn catalog() -> Catalog {
    let mut c = Catalog::new(tag("en"));
    c.load(tag("en"), "en.json", STRINGS_EN).unwrap();
    c
}

fn script() -> Vec<Inputs> {
    use UiAction::*;
    let mut out = Vec::new();
    for action in [
        Focus(SETTINGS),
        Activate(SETTINGS),
        Set(VOLUME, 30_000),
        Activate(MUTE),
        Set(TABS, 2),
        Back,
        Activate(INVENTORY),
        Activate(bag_slot(0)),
        Activate(HAND),
        Move {
            from: bag_slot(1),
            to: BODY,
        },
        Alternate(bag_slot(2)),
        Activate(YES),
        Back,
        Activate(RENAME),
        Activate(NAME_FIELD),
        Text {
            field: NAME_FIELD,
            chunk: UiText::new("Wren").unwrap(),
            last: true,
        },
        Activate(NAME_OK),
        Activate(PLAY),
        Activate(ATTACK),
        Back,
        Activate(QUIT),
        Activate(NO),
    ] {
        out.push(act(action));
        out.push(Inputs::default());
    }
    out
}

/// A theme that differs from the default in its sizes and colours.
fn other_theme() -> Theme {
    let json = include_str!("../src/theme/default.json");
    let mut v: serde_json::Value = serde_json::from_str(json).unwrap();
    v["text"]["body"] = 32.into();
    v["colors"]["focus"] = "#ffffff".into();
    Theme::from_json("other.json", &v.to_string(), None).unwrap()
}

struct Host {
    env: UiEnv,
    theme: Theme,
    view: UiView,
}

/// Every tick's hash and events, with `host` laying out the pre-tick tree first when given.
fn run(host: Option<&Host>, catalog: &Catalog) -> Vec<(StateHash, String)> {
    let mut session: Session<Showcase> = new_session();
    let mut out = Vec::new();
    for inputs in script() {
        if let Some(h) = host {
            let state = session.state();
            let tree = UiTree::of::<Showcase>(state);
            let strings = Strings::new(Some(catalog), &h.env.locale);
            let camera = Showcase::view(state);
            let (laid, _) = layout(&tree, &h.theme, &h.env, &strings, &h.view, Some(&camera));
            assert!(!describe_ui(&tree, &laid, &strings).is_empty());
        }
        let hash = session.step(&inputs);
        out.push((hash, format!("{:?}", session.events())));
    }
    out
}

#[test]
fn hashes_and_events_ignore_how_the_ui_is_presented() {
    let catalog = catalog();
    let bare = run(None, &catalog);
    let mut scrolled = UiView::new();
    scrolled.set_scroll(CONTROLS, [Fx::ZERO, Fx::from_int(90)]);
    let base = UiEnv::headless();
    let envs = [
        base.clone(),
        UiEnv {
            text_scale: TextScale::P200,
            ..base.clone()
        },
        UiEnv {
            contrast: Contrast::High,
            ..base.clone()
        },
        UiEnv {
            locale: tag("ar"),
            reduce_motion: true,
            ..base.clone()
        },
        UiEnv {
            safe_area: Insets {
                top: 0,
                right: 47,
                bottom: 14,
                left: 47,
            },
            ..base.clone()
        },
    ];
    let mut hosts: Vec<Host> = envs
        .into_iter()
        .map(|env| Host {
            env,
            theme: Theme::default(),
            view: UiView::new(),
        })
        .collect();
    hosts.push(Host {
        env: base.clone(),
        theme: other_theme(),
        view: scrolled,
    });
    for (n, host) in hosts.iter().enumerate() {
        assert_eq!(run(Some(host), &catalog), bare, "host {n}");
    }
    assert!(
        bare.iter().any(|(_, events)| events.contains("ui.")),
        "the script emits UI events"
    );
}
