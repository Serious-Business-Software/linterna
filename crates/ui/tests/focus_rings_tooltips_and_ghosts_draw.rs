//! What draws over the widgets (Clarifications, not layout): the focus ring 3 wide outside the focused widget,
//! last in its layer; a 4 wide selection bar inside a selected or held widget's left edge; the tooltip in `small`
//! text with 8, 12, 8, 12 around it, 8 below its widget, in layer 126; and the drag ghost, 64 by 64 under the
//! pointer, in layer 127.

mod support;

use fixed::{Fx, Vec2Fx, WorldPos};
use game::{DrawItem, DrawList, Game, Inputs, Rgba, UiTree};
use locale::{Catalog, Locale};
use support::*;
use ui::{
    Contrast, Layout, Resolver, Strings, Theme, TouchPhase, UiEnv, UiPointer, UiTouch, UiView,
    draw, layout,
};

fn catalog() -> Catalog {
    let en = Locale::parse("en").unwrap();
    let mut c = Catalog::new(en.clone());
    c.load(en, "en.json", STRINGS_EN).unwrap();
    c
}

fn screen(name: &str) -> ShowState {
    every_screen()
        .into_iter()
        .find(|(n, _)| *n == name)
        .expect("a fixture screen")
        .1
}

fn drawn(state: &ShowState, view: &UiView) -> (Layout, Vec<DrawItem>) {
    let catalog = catalog();
    let tree = UiTree::of::<Showcase>(state);
    let env = UiEnv::headless();
    let strings = Strings::new(Some(&catalog), &env.locale);
    let theme = Theme::default();
    let camera = Showcase::view(state);
    let (out, _) = layout(&tree, &theme, &env, &strings, view, Some(&camera));
    let mut list = DrawList::default();
    draw(&tree, &out, &theme, &env, &strings, view, &mut list);
    (out, list.items().iter().map(|e| e.2.clone()).collect())
}

fn color(name: &str) -> Rgba {
    Theme::default().color(name, Contrast::Normal).unwrap()
}

fn fill(r: [i32; 4], color: Rgba, layer: i8) -> DrawItem {
    let half = Vec2Fx::new(Fx(r[2] << 15), Fx(r[3] << 15));
    DrawItem::Fill {
        center: WorldPos::from_units(Fx(r[0] << 16).add(half.x), Fx(r[1] << 16).add(half.y)),
        half,
        shape: game::FillShape::Rect,
        color,
        layer,
    }
}

#[test]
fn the_focus_ring_is_three_wide_outside_and_last() {
    let (out, items) = drawn(&screen("title"), &UiView::new());
    let [x, y, w, h] = out.rect(PLAY).unwrap().to_px();
    let focus = Theme::default().focus_color(Contrast::Normal);
    let ring = [
        fill([x - 3, y - 3, w + 6, 3], focus, 100),
        fill([x - 3, y + h, w + 6, 3], focus, 100),
        fill([x - 3, y, 3, h], focus, 100),
        fill([x + w, y, 3, h], focus, 100),
    ];
    assert_eq!(&items[items.len() - 4..], &ring[..]);
    // On the quit dialog the ring is on No, the first of the focus order, in the dialog's layer.
    let (out, items) = drawn(&screen("confirm_quit"), &UiView::new());
    let [x, y, w, _] = out.rect(NO).unwrap().to_px();
    assert_eq!(
        items[items.len() - 4],
        fill([x - 3, y - 3, w + 6, 3], focus, 111)
    );
}

#[test]
fn a_held_slot_draws_a_selection_bar() {
    let focus = Theme::default().focus_color(Contrast::Normal);
    let (out, held) = drawn(&screen("inventory_held"), &UiView::new());
    let [x, y, _, h] = out.rect(bag_slot(2)).unwrap().to_px();
    let bar = fill([x, y, 4, h], focus, 100);
    assert!(held.contains(&bar));
    let (_, plain) = drawn(&screen("inventory"), &UiView::new());
    assert!(!plain.contains(&bar));
}

#[test]
fn a_held_touch_draws_the_tooltip_and_the_ghost_on_top() {
    let state = screen("inventory");
    let catalog = catalog();
    let tree = UiTree::of::<Showcase>(&state);
    let env = UiEnv::headless();
    let strings = Strings::new(Some(&catalog), &env.locale);
    let mut view = UiView::new();
    let (out, _) = layout(&tree, &Theme::default(), &env, &strings, &view, None);
    let [x, y, w, h] = out.rect(bag_slot(0)).unwrap().to_px();
    let at = Vec2Fx::new(Fx::from_int(x + w / 2), Fx::from_int(y + h / 2));
    let mut resolver = Resolver::new();
    for tick in 0..19 {
        let phase = if tick == 0 {
            TouchPhase::Start
        } else {
            TouchPhase::Move
        };
        let touch = UiTouch {
            id: 1,
            phase,
            pos: at,
        };
        let pointer = UiPointer {
            pos: None,
            buttons: 0,
            wheel: 0,
        };
        let mut inputs = Inputs::default();
        let touches = if tick == 0 { vec![touch] } else { vec![] };
        resolver.resolve(
            &tree,
            &out,
            &env,
            &mut view,
            pointer,
            &touches,
            &[],
            &mut inputs,
        );
    }
    assert_eq!(view.tooltip(), Some(bag_slot(0)));
    assert!(view.drag().is_some());
    let (_, items) = drawn(&state, &view);
    let top: Vec<_> = items
        .iter()
        .filter(|i| {
            matches!(
                i,
                DrawItem::Fill { layer: 126, .. } | DrawItem::Text { layer: 126, .. }
            )
        })
        .collect();
    let small = game::text::FontId::DEFAULT.font().size(20).unwrap();
    let tall = (small.line_height.raw() + 65535) >> 16;
    let wide = (game::text::measure(small, "Sword").0 + 65535) >> 16;
    let tip = [x, y + h + 8, wide + 24, tall + 16];
    assert_eq!(*top[0], fill(tip, color("panel"), 126));
    let text = top.iter().find_map(|i| match i {
        DrawItem::Text { pos, text, px, .. } => Some((*pos, text.clone(), *px)),
        _ => None,
    });
    let pos = WorldPos::from_units(Fx::from_int(tip[0] + 12), Fx::from_int(tip[1] + 8));
    assert_eq!(text, Some((pos, "Sword".to_string(), 20)));
    let ghost = items.last().unwrap();
    let DrawItem::Sprite {
        center,
        half,
        sprite,
        layer,
        ..
    } = ghost
    else {
        panic!("the ghost is drawn last")
    };
    assert_eq!((sprite.name(), *layer), ("sword", 127));
    assert_eq!(*half, Vec2Fx::new(Fx::from_int(32), Fx::from_int(32)));
    assert_eq!(*center, WorldPos::from_units(at.x, at.y));
}
