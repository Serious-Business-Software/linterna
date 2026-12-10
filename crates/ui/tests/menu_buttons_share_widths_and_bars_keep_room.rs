//! Two visual nits found when lane U-3 was reviewed, in the fixture's screens: the tactics action menu's buttons
//! share the column's width instead of each fitting its own label, and the controls list keeps the 6 pixels its
//! scroll bar is drawn in clear of the rows, so the key-cap prompts at the rows' right ends are never under the bar.

mod support;

use game::{Game, UiTree};
use locale::{Catalog, Locale};
use support::*;
use ui::{Layout, Strings, TextScale, Theme, UiEnv, UiView, layout};

fn laid(state: &ShowState, env: &UiEnv) -> (UiTree, Layout) {
    let en = Locale::parse("en").unwrap();
    let mut catalog = Catalog::new(en.clone());
    catalog.load(en, "en.json", STRINGS_EN).unwrap();
    let tree = UiTree::of::<Showcase>(state);
    let strings = Strings::new(Some(&catalog), &env.locale);
    let camera = Showcase::view(state);
    let (theme, view) = (Theme::default(), UiView::new());
    let (out, _) = layout(&tree, &theme, env, &strings, &view, Some(&camera));
    (tree, out)
}

fn screen(name: &str) -> ShowState {
    every_screen()
        .into_iter()
        .find(|(n, _)| *n == name)
        .map(|(_, s)| s)
        .expect("a fixture screen")
}

fn envs() -> Vec<UiEnv> {
    [TextScale::P100, TextScale::P200]
        .into_iter()
        .map(|text_scale| UiEnv {
            text_scale,
            ..UiEnv::headless()
        })
        .collect()
}

#[test]
fn the_action_menu_buttons_share_the_column_width() {
    for env in envs() {
        let (_, out) = laid(&screen("tactics"), &env);
        let menu = out.rect(ACTIONS).unwrap().to_px();
        let rects: Vec<[i32; 4]> = [ATTACK, SKILL, ITEM, WAIT]
            .map(|id| out.rect(id).unwrap().to_px())
            .to_vec();
        for r in &rects {
            assert_eq!(r[0], menu[0] + 8, "{rects:?} in {menu:?}");
            assert_eq!(r[2], menu[2] - 16, "{rects:?} in {menu:?}");
        }
    }
}

#[test]
fn list_rows_stay_clear_of_the_scroll_bar() {
    for env in envs() {
        let (tree, out) = laid(&screen("settings_controls"), &env);
        let list = out.rect(CONTROLS).unwrap().to_px();
        let content = out.content_size(CONTROLS).unwrap().map(|v| v.0 >> 16);
        assert!(content[1] > list[3], "the list scrolls: {content:?}");
        let bar = list[0] + list[2] - 6;
        let inside = tree.index(CONTROLS).unwrap();
        let mut rows = 0;
        for (i, w) in tree.widgets().iter().enumerate() {
            let mut up = w.parent;
            while let Some(p) = up.filter(|&p| p != inside) {
                up = tree.widgets()[p].parent;
            }
            if up.is_none() {
                continue;
            }
            rows += 1;
            let r = out.rect_at(i).to_px();
            assert!(
                r[0] + r[2] <= bar,
                "widget {i} at {r:?} reaches the bar at {bar}"
            );
        }
        assert!(rows >= 16, "{rows} widgets in the list");
    }
}
