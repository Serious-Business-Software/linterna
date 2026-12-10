//! Conformance test 9 of the UI toolkit contract, extended for lane U-4 (Fixed rules 1 and 10): the same recorded
//! actions give the same hashes and events when each tick also passes through the resolver with input that is
//! presentation only (a pointer hovering with no button, a touch held on empty screen, IME composition), under
//! every input kind and the other environments of the first test 9 file. The resolver passes the recorded action
//! through unchanged and records nothing of its own.

mod support;

use fixed::{Fx, StateHash, Vec2Fx};
use game::platform::InputKind;
use game::session::Session;
use game::{Game, Inputs, UiAction, UiText, UiTree};
use locale::{Catalog, Locale};
use support::*;
use ui::{
    Contrast, Insets, Resolver, Strings, TextEvent, TextScale, Theme, TouchPhase, UiEnv, UiPointer,
    UiTouch, UiView, layout,
};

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

/// Every tick's hash and events; with an environment, each tick is first resolved with presentation-only input.
fn run(env: Option<&UiEnv>, catalog: &Catalog) -> Vec<(StateHash, String)> {
    let mut session: Session<Showcase> = new_session();
    let mut resolver = Resolver::new();
    let mut view = UiView::new();
    let mut out = Vec::new();
    for (tick, scripted) in script().into_iter().enumerate() {
        let mut inputs = scripted;
        if let Some(env) = env {
            let state = session.state();
            let tree = UiTree::of::<Showcase>(state);
            let strings = Strings::new(Some(catalog), &env.locale);
            let camera = Showcase::view(state);
            let theme = Theme::default();
            let (laid, _) = layout(&tree, &theme, env, &strings, &view, Some(&camera));
            let t = tick as i32;
            let pointer = UiPointer {
                pos: Some(Vec2Fx::new(
                    Fx::from_int(t * 29 % 1280),
                    Fx::from_int(t * 17 % 720),
                )),
                buttons: 0,
                wheel: 0,
            };
            let phase = if tick == 0 {
                TouchPhase::Start
            } else {
                TouchPhase::Move
            };
            let touch = UiTouch {
                id: 4,
                phase,
                pos: Vec2Fx::new(Fx::from_int(2), Fx::from_int(2)),
            };
            let text = [TextEvent::Preedit(format!("compose {tick}"))];
            resolver.resolve(
                &tree,
                &laid,
                env,
                &mut view,
                pointer,
                &[touch],
                &text,
                &mut inputs,
            );
            assert_eq!(inputs, scripted, "tick {tick}: the resolver adds nothing");
        }
        let hash = session.step(&inputs);
        out.push((hash, format!("{:?}", session.events())));
    }
    out
}

#[test]
fn input_resolution_and_the_input_kind_never_reach_the_hash() {
    let catalog = catalog();
    let bare = run(None, &catalog);
    let base = UiEnv::headless();
    assert_eq!(base.last_input, InputKind::KeyboardMouse);
    let envs = [
        base.clone(),
        UiEnv {
            last_input: InputKind::Touch,
            ..base.clone()
        },
        UiEnv {
            last_input: InputKind::Controller,
            text_scale: TextScale::P200,
            ..base.clone()
        },
        UiEnv {
            contrast: Contrast::High,
            locale: tag("ar"),
            reduce_motion: true,
            ..base.clone()
        },
        UiEnv {
            last_input: InputKind::Touch,
            safe_area: Insets {
                top: 0,
                right: 47,
                bottom: 14,
                left: 47,
            },
            ..base.clone()
        },
    ];
    for (n, env) in envs.iter().enumerate() {
        assert_eq!(run(Some(env), &catalog), bare, "environment {n}");
    }
    assert!(bare.iter().any(|(_, events)| events.contains("ui.")));
}
