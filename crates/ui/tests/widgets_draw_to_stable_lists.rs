//! Conformance test 22 of the UI toolkit contract (Fixed rule 17): the draw lists of every fixture screen in both
//! contrasts and at 100 and 200 percent are stable: drawing twice gives the same list, ids run from `0xF000_0000`
//! in order, every item is in `Space::Screen` with `snap` set, in its root's layer, and exactly the items inside a
//! scroll viewport are clipped to it. The lists are frozen in `tests/data/draws`; set `LINTERNA_BLESS=1` to write
//! them after a deliberate change, then review the diff.

mod support;

use game::widget::Role;
use game::{ClipRect, DrawItem, DrawList, Game, Space, UiTree};
use locale::{Catalog, Locale};
use std::path::PathBuf;
use support::*;
use ui::{Contrast, Layout, Strings, TextScale, Theme, UiEnv, UiView, draw, layout};

fn catalog() -> Catalog {
    let en = Locale::parse("en").unwrap();
    let mut c = Catalog::new(en.clone());
    c.load(en, "en.json", STRINGS_EN).unwrap();
    c
}

fn drawn(state: &ShowState, env: &UiEnv, catalog: &Catalog) -> (UiTree, Layout, DrawList) {
    let tree = UiTree::of::<Showcase>(state);
    let strings = Strings::new(Some(catalog), &env.locale);
    let (theme, view) = (Theme::default(), UiView::new());
    let camera = Showcase::view(state);
    let (out, _) = layout(&tree, &theme, env, &strings, &view, Some(&camera));
    let mut list = DrawList::default();
    draw(&tree, &out, &theme, env, &strings, &view, &mut list);
    (tree, out, list)
}

fn layer_of(item: &DrawItem) -> i8 {
    match item {
        DrawItem::Fill { layer, .. }
        | DrawItem::Text { layer, .. }
        | DrawItem::Sprite { layer, .. }
        | DrawItem::SpriteRect { layer, .. } => *layer,
        other => panic!("the UI drew {other:?}"),
    }
}

fn envs() -> Vec<(&'static str, UiEnv)> {
    let base = UiEnv::headless();
    vec![
        ("", base.clone()),
        (
            "_high",
            UiEnv {
                contrast: Contrast::High,
                ..base.clone()
            },
        ),
        (
            "_200",
            UiEnv {
                text_scale: TextScale::P200,
                ..base
            },
        ),
    ]
}

/// The layers the tree's roots may use: one per screen from 100 and one per modal from 111, plus the scrim's.
fn layers(tree: &UiTree) -> Vec<i8> {
    let roots = tree.widgets().iter().filter(|w| w.parent.is_none());
    let (mut screens, mut modals, mut out) = (0, 0, Vec::new());
    for w in roots {
        if w.role == Role::Modal {
            out.extend([110, 111 + modals]);
            modals += 1;
        } else {
            out.push(100 + screens);
            screens += 1;
        }
    }
    out
}

#[test]
fn clips_are_a_screen_side_channel() {
    let mut list = DrawList::default();
    let item = |layer| DrawItem::Fill {
        center: Default::default(),
        half: Default::default(),
        shape: game::FillShape::Rect,
        color: game::Rgba::rgb(1, 2, 3),
        layer,
    };
    let clip = ClipRect::new(-4, 10, 300, 20);
    list.push(1, false, item(0));
    list.push_clipped(2, true, item(1), clip);
    list.push_in(Space::Screen, 3, false, item(2));
    assert_eq!(list.clip(0), None);
    assert_eq!(list.clip(1), Some(clip));
    assert_eq!(list.space(1), Space::Screen);
    assert_eq!((list.clip(2), list.clip(3)), (None, None));
    let copy = list.clone();
    assert_eq!(copy, list);
    assert!(format!("{list:?}").contains("clips"));
    list.clear();
    assert_eq!(list.clip(1), None);
    // A list without clips prints as before clips existed, so the frozen hashes of its text keep their values.
    list.push(1, false, item(0));
    let text = format!("{list:?}");
    assert!(
        text.ends_with("materials: [] }") && !text.contains("clips"),
        "{text}"
    );
}

#[test]
fn every_screen_draws_a_stable_list() {
    let catalog = catalog();
    for (name, state) in every_screen() {
        for (suffix, env) in envs() {
            let (tree, out, list) = drawn(&state, &env, &catalog);
            let (_, _, again) = drawn(&state, &env, &catalog);
            assert_eq!(list, again, "{name}{suffix} twice");
            let allowed = layers(&tree);
            let viewports: Vec<ClipRect> = (0..tree.widgets().len())
                .filter_map(|i| out.clip(i))
                .map(|r| {
                    let [x, y, w, h] = r.to_px();
                    ClipRect::new(x as i16, y as i16, w as u16, h as u16)
                })
                .collect();
            for (n, (id, snap, item)) in list.items().iter().enumerate() {
                assert_eq!(*id, 0xF000_0000 + n as u32, "{name}{suffix} item {n}");
                assert!(
                    *snap && list.space(n) == Space::Screen,
                    "{name}{suffix} {n}"
                );
                let layer = layer_of(item);
                let overlay = layer == 126 || layer == 127;
                assert!(allowed.contains(&layer) || overlay, "{name}{suffix} {n}");
                if let Some(clip) = list.clip(n) {
                    assert!(viewports.contains(&clip), "{name}{suffix} {n}: {clip:?}");
                }
            }
            let clipped = (0..list.items().len()).any(|n| list.clip(n).is_some());
            assert_eq!(clipped, name == "settings_controls", "{name}{suffix}");
        }
    }
}

#[test]
fn list_rows_are_clipped_to_the_viewport() {
    let catalog = catalog();
    let state = every_screen()
        .into_iter()
        .find(|(n, _)| *n == "settings_controls")
        .unwrap()
        .1;
    let (tree, out, list) = drawn(&state, &UiEnv::headless(), &catalog);
    let [x, y, w, h] = out.rect(CONTROLS).unwrap().to_px();
    let viewport = ClipRect::new(x as i16, y as i16, w as u16, h as u16);
    let rows = tree
        .widgets()
        .iter()
        .filter(|w| w.role == Role::Row)
        .count();
    assert!(rows >= 8);
    // Every row's label is clipped to the viewport, and nothing outside the list is.
    let texts: Vec<(String, Option<ClipRect>)> = list
        .items()
        .iter()
        .enumerate()
        .filter_map(|(n, e)| match &e.2 {
            DrawItem::Text { text, .. } => Some((text.clone(), list.clip(n))),
            _ => None,
        })
        .collect();
    for (text, clip) in &texts {
        let inside = [
            "Action",
            "Start",
            "Secondary",
            "Run",
            "Interact",
            "Sleep",
            "Pause",
        ];
        if inside.contains(&text.as_str()) {
            assert_eq!(*clip, Some(viewport), "{text}");
        }
        if text == "Settings" || text == "Press " {
            assert_eq!(*clip, None, "{text}");
        }
    }
}

#[test]
fn every_screen_draws_as_frozen() {
    let catalog = catalog();
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/draws");
    let bless = std::env::var_os("LINTERNA_BLESS").is_some();
    let mut wrong = Vec::new();
    for (name, state) in every_screen() {
        for (suffix, env) in envs() {
            let (_, _, list) = drawn(&state, &env, &catalog);
            let mut text = String::new();
            for (n, (id, snap, item)) in list.items().iter().enumerate() {
                let clip = list.clip(n);
                text.push_str(&format!("{id:#x} {snap} {clip:?} {item:?}\n"));
            }
            let path = dir.join(format!("{name}{suffix}.txt"));
            if bless {
                std::fs::create_dir_all(&dir).unwrap();
                std::fs::write(&path, &text).unwrap();
            }
            if std::fs::read_to_string(&path).unwrap_or_default() != text {
                wrong.push(format!("{name}{suffix}"));
            }
        }
    }
    assert!(wrong.is_empty(), "differ from the frozen lists: {wrong:?}");
}
