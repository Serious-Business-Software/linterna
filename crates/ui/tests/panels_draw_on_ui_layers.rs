//! The UI's draw core (Fixed rule 17): items go in `Space::Screen` with `snap` set and ids from `0xF000_0000`
//! upward in tree order; screens draw in layers 100 to 109, a modal's scrim in 110 over the whole virtual screen
//! and modals from 111; a panel class draws its fill and then its border inside its rectangle, or a nine-slice
//! sprite when the theme names one; an empty tree appends nothing.

mod support;

use fixed::{Fx, Vec2Fx, WorldPos};
use game::widget::Role;
use game::{DrawItem, DrawList, Game, Rgba, Space, UiTree};
use support::*;
use ui::{Contrast, Layout, Strings, Theme, UiEnv, UiView, draw, layout};

fn screen(name: &str) -> ShowState {
    every_screen()
        .into_iter()
        .find(|(n, _)| *n == name)
        .expect("a fixture screen")
        .1
}

fn drawn(state: &ShowState, theme: &Theme) -> (UiTree, Layout, DrawList) {
    let tree = UiTree::of::<Showcase>(state);
    let env = UiEnv::headless();
    let strings = Strings::new(None, &env.locale);
    let view = UiView::new();
    let camera = Showcase::view(state);
    let (out, _) = layout(&tree, theme, &env, &strings, &view, Some(&camera));
    let mut list = DrawList::default();
    draw(&tree, &out, theme, &env, &strings, &view, &mut list);
    (tree, out, list)
}

fn fill(x: i32, y: i32, w: i32, h: i32, color: Rgba, layer: i8) -> DrawItem {
    let half = Vec2Fx::new(Fx(w << 15), Fx(h << 15));
    DrawItem::Fill {
        center: WorldPos::from_units(Fx(x << 16).add(half.x), Fx(y << 16).add(half.y)),
        half,
        shape: game::FillShape::Rect,
        color,
        layer,
    }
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

fn panel_index(tree: &UiTree, class: &str) -> usize {
    let found = tree.widgets().iter().position(|w| w.class == Some(class));
    found.expect("a panel")
}

#[test]
fn an_empty_tree_appends_nothing() {
    let mut list = DrawList::default();
    list.push(7, false, fill(0, 0, 4, 4, Rgba::rgb(1, 2, 3), 0));
    let before = list.clone();
    let env = UiEnv::headless();
    let strings = Strings::new(None, &env.locale);
    let tree = UiTree::default();
    let theme = Theme::default();
    let (out, _) = layout(&tree, &theme, &env, &strings, &UiView::new(), None);
    draw(
        &tree,
        &out,
        &theme,
        &env,
        &strings,
        &UiView::new(),
        &mut list,
    );
    assert_eq!(list, before);
}

#[test]
fn items_are_screen_space_snapped_with_ids_in_order() {
    for (name, state) in every_screen() {
        let (_, _, list) = drawn(&state, &Theme::default());
        assert!(!list.items().is_empty(), "{name} draws something");
        for (n, (id, snap, item)) in list.items().iter().enumerate() {
            assert_eq!(*id, 0xF000_0000 + n as u32, "{name} item {n}");
            assert!(*snap, "{name} item {n} snaps");
            assert_eq!(list.space(n), Space::Screen, "{name} item {n}");
            assert!((100..=127).contains(&layer_of(item)), "{name} item {n}");
        }
        assert!(list.duplicate_ids().is_empty());
    }
}

#[test]
fn a_panel_draws_its_fill_then_its_border() {
    let theme = Theme::default();
    let (tree, out, list) = drawn(&screen("settings_sound"), &theme);
    let [x, y, w, h] = out.rect_at(panel_index(&tree, "panel")).to_px();
    let c = |name: &str| theme.color(name, Contrast::Normal).unwrap();
    let items: Vec<DrawItem> = list.items().iter().map(|e| e.2.clone()).collect();
    let (panel, edge) = (c("panel"), c("edge"));
    let want = [
        fill(x, y, w, h, panel, 100),
        fill(x, y, w, 2, edge, 100),
        fill(x, y + h - 2, w, 2, edge, 100),
        fill(x, y + 2, 2, h - 4, edge, 100),
        fill(x + w - 2, y + 2, 2, h - 4, edge, 100),
    ];
    let at = items.iter().position(|i| *i == want[0]).expect("the panel");
    assert_eq!(&items[at..at + 5], &want[..]);
    // Nothing of the screen comes before its panel: the screen and its column are drawn first.
    assert!(at <= 1, "the panel is drawn first, at {at}");
}

#[test]
fn a_modal_draws_over_a_scrim_over_the_screens() {
    let theme = Theme::default();
    let (tree, out, list) = drawn(&screen("confirm_quit"), &theme);
    let scrim = theme.color("scrim", Contrast::Normal).unwrap();
    let items = list.items();
    let at = items
        .iter()
        .position(|e| e.2 == fill(0, 0, 1280, 720, scrim, 110))
        .expect("a scrim over the whole virtual screen");
    assert!(items[..at].iter().all(|e| layer_of(&e.2) == 100));
    assert!(items[at + 1..].iter().all(|e| layer_of(&e.2) == 111));
    let dialog = panel_index(&tree, "dialog");
    assert_eq!(tree.widgets()[dialog].role, Role::Column);
    let [x, y, w, h] = out.rect_at(dialog).to_px();
    let panel = theme.color("panel", Contrast::Normal).unwrap();
    assert_eq!(items[at + 1].2, fill(x, y, w, h, panel, 111));
    let edge = theme.color("edge", Contrast::Normal).unwrap();
    assert_eq!(items[at + 2].2, fill(x, y, w, 3, edge, 111));
}

#[test]
fn a_sprite_style_draws_a_nine_slice() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/src/theme/default.json");
    let json = std::fs::read_to_string(path).unwrap();
    let old = r#"".panel": { "normal": { "fill": "panel", "border": "edge", "border_width": 2 } }"#;
    assert!(json.contains(old));
    let json = json.replace(old, r#"".panel": { "normal": { "sprite": "panel" } }"#);
    let theme = Theme::from_json("sliced.json", &json, Some(&ATLAS)).unwrap();
    let (tree, out, list) = drawn(&screen("settings_sound"), &theme);
    let [x, y, w, h] = out.rect_at(panel_index(&tree, "panel")).to_px();
    let pieces: Vec<_> = list
        .items()
        .iter()
        .filter_map(|e| match &e.2 {
            DrawItem::SpriteRect {
                center,
                half,
                sprite,
                source,
                layer,
                ..
            } => Some((*center, *half, *sprite, *source, *layer)),
            _ => None,
        })
        .collect();
    assert_eq!(pieces.len(), 9);
    let mut area = 0i64;
    for (center, half, sprite, source, layer) in &pieces {
        assert_eq!((*sprite, *layer), (sprite_named("panel"), 100));
        assert_eq!([source.w, source.h], [8, 8]);
        let c = WorldPos::default().delta_to(*center);
        let (cx, cy) = (c.x, c.y);
        assert!(cx - half.x >= Fx(x << 16) && cx + half.x <= Fx((x + w) << 16));
        assert!(cy - half.y >= Fx(y << 16) && cy + half.y <= Fx((y + h) << 16));
        area += i64::from(half.x.raw() >> 15) * i64::from(half.y.raw() >> 15);
    }
    assert_eq!(
        area,
        i64::from(w) * i64::from(h),
        "the pieces tile the panel"
    );
}

fn sprite_named(name: &str) -> game::SpriteId {
    sprite(name)
}
