//! Conformance test 16 of the UI toolkit contract: every fixture screen at 100, 125, 150 and 200 percent text,
//! on a desktop and on a phone's safe area. Text takes Fixed rule 13's packed size with its `FontSize` warnings,
//! panels only grow as the text grows, no two siblings overlap, and everything stays inside the safe area unless a
//! scroll area clips it.

mod support;

use game::widget::Role;
use game::{Game, UiTree};
use locale::{Catalog, Locale};
use std::collections::BTreeSet;
use support::*;
use ui::{Insets, Layout, Strings, TextScale, Theme, UiEnv, UiView, UiWarning, layout};

const SCALES: [TextScale; 4] = [
    TextScale::P100,
    TextScale::P125,
    TextScale::P150,
    TextScale::P200,
];

/// A phone held sideways, in virtual pixels.
const PHONE: Insets = Insets {
    top: 0,
    right: 47,
    bottom: 14,
    left: 47,
};

fn catalog() -> Catalog {
    let en = Locale::parse("en").unwrap();
    let mut c = Catalog::new(en.clone());
    c.load(en, "en.json", STRINGS_EN).unwrap();
    c
}

fn lay(state: &ShowState, env: &UiEnv, catalog: &Catalog) -> (UiTree, Layout, Vec<UiWarning>) {
    let tree = UiTree::of::<Showcase>(state);
    let strings = Strings::new(Some(catalog), &env.locale);
    let camera = Showcase::view(state);
    let (out, warnings) = layout(
        &tree,
        &Theme::default(),
        env,
        &strings,
        &UiView::new(),
        Some(&camera),
    );
    (tree, out, warnings)
}

fn overlap(a: [i32; 4], b: [i32; 4]) -> bool {
    a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3]
}

/// The packed size each text style draws at, by scale (styles 20, 24, 32 and 48 at 100%).
fn ladder(style_px: u16, scale: TextScale) -> u16 {
    let table = [
        (20, [20, 24, 24, 40]),
        (24, [24, 24, 32, 48]),
        (32, [32, 40, 48, 64]),
        (48, [48, 48, 64, 64]),
    ];
    let row = table.iter().find(|(s, _)| *s == style_px).unwrap().1;
    row[SCALES.iter().position(|&s| s == scale).unwrap()]
}

#[test]
fn every_screen_at_every_scale_stays_apart_and_inside() {
    let catalog = catalog();
    for safe in [Insets::default(), PHONE] {
        let frame = [
            i32::from(safe.left),
            i32::from(safe.top),
            1280 - i32::from(safe.right),
            720 - i32::from(safe.bottom),
        ];
        for scale in SCALES {
            let env = UiEnv {
                text_scale: scale,
                safe_area: safe,
                ..UiEnv::headless()
            };
            for (name, state) in every_screen() {
                let (tree, out, _) = lay(&state, &env, &catalog);
                let widgets = tree.widgets();
                for (i, w) in widgets.iter().enumerate() {
                    let [x, y, wd, h] = out.rect_at(i).to_px();
                    if out.clip(i).is_none() {
                        let inside = x >= frame[0]
                            && y >= frame[1]
                            && x + wd <= frame[2]
                            && y + h <= frame[3];
                        assert!(
                            inside,
                            "{name} {scale:?} {safe:?}: widget {i} at {:?}",
                            [x, y, wd, h]
                        );
                    }
                    let Some(p) = w.parent else { continue };
                    if widgets[p].role == Role::Stack {
                        continue;
                    }
                    for j in (i + 1..widgets.len()).filter(|&j| widgets[j].parent == Some(p)) {
                        let (a, b) = (out.rect_at(i).to_px(), out.rect_at(j).to_px());
                        assert!(
                            !overlap(a, b),
                            "{name} {scale:?}: siblings {i} {a:?} and {j} {b:?}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn panels_grow_with_the_text() {
    let catalog = catalog();
    for (name, state) in every_screen() {
        let mut last: Option<Vec<[i32; 2]>> = None;
        for scale in SCALES {
            let env = UiEnv {
                text_scale: scale,
                ..UiEnv::headless()
            };
            let (tree, out, _) = lay(&state, &env, &catalog);
            let roots: Vec<[i32; 2]> = (0..tree.widgets().len())
                .filter(|&i| tree.widgets()[i].parent.is_none())
                .map(|i| {
                    let [_, _, w, h] = out.rect_at(i).to_px();
                    [w, h]
                })
                .collect();
            if let Some(before) = &last {
                for (a, b) in before.iter().zip(&roots) {
                    assert!(
                        b[0] >= a[0] && b[1] >= a[1],
                        "{name} {scale:?}: {a:?} then {b:?}"
                    );
                }
            }
            last = Some(roots);
        }
    }
}

#[test]
fn text_takes_the_packed_size_and_warns_once() {
    let catalog = catalog();
    let tabs = UiWarning::Overflow {
        id: Some(TABS),
        key: "",
    };
    let expected: [Vec<UiWarning>; 4] = [
        vec![],
        vec![
            UiWarning::FontSize {
                wanted: 25,
                used: 24,
            },
            UiWarning::FontSize {
                wanted: 30,
                used: 24,
            },
        ],
        vec![
            UiWarning::FontSize {
                wanted: 30,
                used: 24,
            },
            UiWarning::FontSize {
                wanted: 36,
                used: 32,
            },
        ],
        vec![tabs],
    ];
    for (k, scale) in SCALES.into_iter().enumerate() {
        let env = UiEnv {
            text_scale: scale,
            ..UiEnv::headless()
        };
        let mut seen: Vec<UiWarning> = Vec::new();
        for (name, state) in every_screen() {
            let (tree, out, warnings) = lay(&state, &env, &catalog);
            let unique: BTreeSet<String> = warnings.iter().map(|w| format!("{w:?}")).collect();
            assert_eq!(
                unique.len(),
                warnings.len(),
                "{name} {scale:?}: each warning once"
            );
            for w in warnings {
                if !seen.contains(&w) {
                    seen.push(w);
                }
            }
            for (i, w) in tree.widgets().iter().enumerate() {
                let Some(text) = out.text(i) else { continue };
                let style = match w.class {
                    Some("small") => 20,
                    Some("heading") => 32,
                    Some("title") => 48,
                    _ => 24,
                };
                assert_eq!(
                    text.px,
                    ladder(style, scale),
                    "{name} {scale:?}: widget {i}"
                );
            }
        }
        let mut want = expected[k].clone();
        want.sort_by_key(|w| format!("{w:?}"));
        let mut got = seen;
        got.sort_by_key(|w| format!("{w:?}"));
        assert_eq!(got, want, "{scale:?}");
    }
}
