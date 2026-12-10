//! `ui::Host`, the piece every runner keeps: it resolves a due tick, draws the live view and draws captures exactly
//! as the parts it wraps do by hand, reports each warning once, does nothing for a game without widgets, and swaps
//! in a watched theme only when the file passes.

mod support;

use fixed::{Fx, Vec2Fx, WorldPos};
use game::mouse_buttons::LEFT;
use game::{DrawList, Game, Inputs, MouseInput, UiAction, UiTree};
use locale::{Catalog, Locale};
use support::*;
use ui::{
    Host, Resolver, Strings, TextEvent, Theme, ThemeWatch, UiEnv, UiPointer, UiView, UiWarning,
    draw, draw_settled, layout,
};

fn catalog() -> Catalog {
    let en = Locale::parse("en").unwrap();
    let mut c = Catalog::new(en.clone());
    c.load(en, "en.json", STRINGS_EN).unwrap();
    c
}

fn host() -> Host {
    Host::new(Theme::default(), Some(catalog()), UiEnv::headless(), 60)
}

fn pointer(p: [i32; 2], buttons: u8) -> UiPointer {
    UiPointer {
        pos: Some(Vec2Fx::new(Fx::from_int(p[0]), Fx::from_int(p[1]))),
        buttons,
        wheel: 0,
    }
}

fn mouse(buttons: u8) -> Inputs {
    Inputs {
        mouse: Some(MouseInput {
            pos: WorldPos::default(),
            buttons,
            wheel: 0,
        }),
        ..Inputs::default()
    }
}

fn centre(host: &Host, state: &ShowState, id: game::WidgetId) -> [i32; 2] {
    let tree = UiTree::of::<Showcase>(state);
    let (laid, _) = host.layout(&tree, &Showcase::view(state));
    let [x, y, w, h] = laid.rect(id).unwrap().to_px();
    [x + w / 2, y + h / 2]
}

#[test]
fn a_click_records_what_a_bare_resolver_records_and_consumes_the_button() {
    let mut host = host();
    let mut bare = Resolver::new();
    let mut bare_view = UiView::new();
    let state = start();
    let tree = UiTree::of::<Showcase>(&state);
    let camera = Showcase::view(&state);
    let at = centre(&host, &state, SETTINGS);
    let c = catalog();
    let env = UiEnv::headless();
    for buttons in [LEFT, 0] {
        let mut ours = mouse(buttons);
        let cues = host.resolve(&tree, &camera, pointer(at, buttons), &[], &[], &mut ours);
        let strings = Strings::new(Some(&c), &env.locale);
        let (laid, _) = layout(
            &tree,
            &Theme::default(),
            &env,
            &strings,
            &bare_view,
            Some(&camera),
        );
        let mut theirs = mouse(buttons);
        let expected = bare.resolve(
            &tree,
            &laid,
            &env,
            &mut bare_view,
            pointer(at, buttons),
            &[],
            &[],
            &mut theirs,
        );
        assert_eq!(ours, theirs);
        assert_eq!(cues, expected);
        assert_eq!(ours.mouse.unwrap().buttons, 0, "the press is consumed");
    }
    let mut last = mouse(0);
    host.resolve(&tree, &camera, pointer(at, 0), &[], &[], &mut last);
    assert_eq!(last.ui, None);
}

#[test]
fn the_released_click_is_an_activation() {
    let mut host = host();
    let state = start();
    let tree = UiTree::of::<Showcase>(&state);
    let camera = Showcase::view(&state);
    let at = centre(&host, &state, SETTINGS);
    let mut press = mouse(LEFT);
    host.resolve(&tree, &camera, pointer(at, LEFT), &[], &[], &mut press);
    let mut release = mouse(0);
    host.resolve(&tree, &camera, pointer(at, 0), &[], &[], &mut release);
    assert_eq!(release.ui, Some(UiAction::Activate(SETTINGS)));
}

#[test]
fn the_live_draw_and_the_capture_match_the_parts() {
    let mut host = host();
    let c = catalog();
    let env = UiEnv::headless();
    for (name, state) in every_screen() {
        let tree = UiTree::of::<Showcase>(&state);
        let camera = Showcase::view(&state);
        let strings = Strings::new(Some(&c), &env.locale);
        let theme = Theme::default();
        let (laid, _) = layout(&tree, &theme, &env, &strings, &UiView::new(), Some(&camera));
        let mut by_hand = DrawList::default();
        draw(
            &tree,
            &laid,
            &theme,
            &env,
            &strings,
            &UiView::new(),
            &mut by_hand,
        );
        let mut live = DrawList::default();
        host.draw(&tree, &camera, &mut live);
        assert_eq!(format!("{live:?}"), format!("{by_hand:?}"), "{name}");
        let mut settled = DrawList::default();
        draw_settled(&tree, Some(&camera), &theme, &env, &strings, &mut settled);
        let mut captured = DrawList::default();
        host.draw_settled(&tree, &camera, &mut captured);
        assert_eq!(format!("{captured:?}"), format!("{settled:?}"), "{name}");
    }
}

#[test]
fn a_hover_shows_live_and_never_in_a_capture() {
    let mut host = host();
    let state = start();
    let tree = UiTree::of::<Showcase>(&state);
    let camera = Showcase::view(&state);
    let at = centre(&host, &state, RENAME);
    host.resolve(
        &tree,
        &camera,
        pointer(at, 0),
        &[],
        &[],
        &mut Inputs::default(),
    );
    assert_eq!(host.view().hover(), Some(RENAME));
    let (mut live, mut shot, mut fresh) = Default::default();
    host.draw(&tree, &camera, &mut live);
    host.draw_settled(&tree, &camera, &mut shot);
    Host::new(Theme::default(), Some(catalog()), UiEnv::headless(), 60)
        .draw(&tree, &camera, &mut fresh);
    let text = |l: &DrawList| format!("{l:?}");
    assert_ne!(text(&live), text(&fresh));
    assert_eq!(text(&shot), text(&fresh));
}

#[test]
fn warnings_are_returned_once() {
    let mut host = Host::new(Theme::default(), None, UiEnv::headless(), 60);
    let state = start();
    let tree = UiTree::of::<Showcase>(&state);
    let camera = Showcase::view(&state);
    let first = host.draw(&tree, &camera, &mut DrawList::default());
    assert!(
        first
            .iter()
            .any(|w| matches!(w, UiWarning::MissingKey(k) if k == "title.play")),
        "{first:?}"
    );
    assert!(
        host.draw(&tree, &camera, &mut DrawList::default())
            .is_empty()
    );
}

#[test]
fn an_empty_tree_changes_no_input_and_draws_nothing() {
    let mut host = host();
    let tree = UiTree::default();
    let camera = Showcase::view(&start());
    let mut inputs = mouse(LEFT);
    inputs.players[0].buttons = game::buttons::ACTION;
    let before = inputs;
    let text = [TextEvent::Commit("x".into())];
    let cues = host.resolve(
        &tree,
        &camera,
        pointer([10, 10], LEFT),
        &[],
        &text,
        &mut inputs,
    );
    assert!(cues.is_empty());
    assert_eq!(inputs, before);
    host.advance(&tree, 16);
    let mut out = DrawList::default();
    assert!(host.draw(&tree, &camera, &mut out).is_empty());
    assert!(out.items().is_empty());
    draw_settled(
        &tree,
        Some(&camera),
        &Theme::default(),
        &UiEnv::headless(),
        &Strings::new(None, &UiEnv::headless().locale),
        &mut out,
    );
    assert!(out.items().is_empty());
}

#[test]
fn editing_follows_the_name_field() {
    let mut host = host();
    let state = ShowState {
        screen: Screen::Name,
        ..start()
    };
    let tree = UiTree::of::<Showcase>(&state);
    let camera = Showcase::view(&state);
    assert!(!host.editing());
    let mut inputs = Inputs {
        ui: Some(UiAction::Activate(NAME_FIELD)),
        ..Inputs::default()
    };
    host.resolve(&tree, &camera, UiPointer::default(), &[], &[], &mut inputs);
    assert!(host.editing());
    host.blur();
    assert!(!host.editing());
}

#[test]
fn a_watched_theme_changes_only_when_the_file_passes() {
    let dir = std::env::temp_dir().join(format!("linterna-host-theme-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("theme.json");
    let (watch, error) = ThemeWatch::new(&path, None);
    assert!(error.is_none());
    let mut host = host().watching(watch);
    assert_eq!(host.poll_theme(), None);
    std::fs::write(&path, "{ not json").unwrap();
    assert!(matches!(host.poll_theme(), Some(Err(_))));
    assert_eq!(
        host.theme().color("scrim", ui::Contrast::Normal),
        Theme::default().color("scrim", ui::Contrast::Normal)
    );
    std::fs::remove_dir_all(&dir).unwrap();
}
