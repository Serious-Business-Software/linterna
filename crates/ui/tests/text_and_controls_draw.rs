//! Labels, rich text, images, buttons, toggles and progress bars draw their content inside their boxes by the
//! default theme metrics: text from the layout's lines (buttons centred), text colours as the nearest palette
//! colour, the toggle's 32 by 32 box with a mark when on, the progress fill and sprites over image rectangles.

mod support;

use fixed::{Fx, Vec2Fx, WorldPos};
use game::text::{Align, FontId};
use game::{Color, DrawItem, DrawList, Game, Rgba, UiTree, WidgetId};
use locale::{Catalog, Locale};
use support::*;
use ui::{Contrast, Layout, Strings, Theme, UiEnv, UiView, draw, layout, text_color};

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

fn drawn(state: &ShowState) -> (UiTree, Layout, Vec<DrawItem>) {
    let catalog = catalog();
    let tree = UiTree::of::<Showcase>(state);
    let env = UiEnv::headless();
    let strings = Strings::new(Some(&catalog), &env.locale);
    let (theme, view) = (Theme::default(), UiView::new());
    let camera = Showcase::view(state);
    let (out, _) = layout(&tree, &theme, &env, &strings, &view, Some(&camera));
    let mut list = DrawList::default();
    draw(&tree, &out, &theme, &env, &strings, &view, &mut list);
    // Tactics has three screens in layers 100 to 102; compare items as if in one layer.
    let items = list
        .items()
        .iter()
        .map(|e| {
            let mut item = e.2.clone();
            if let DrawItem::Fill { layer, .. }
            | DrawItem::Text { layer, .. }
            | DrawItem::Sprite { layer, .. } = &mut item
            {
                *layer = 100;
            }
            item
        })
        .collect();
    (tree, out, items)
}

fn color(name: &str) -> Rgba {
    Theme::default().color(name, Contrast::Normal).unwrap()
}

fn text(x: i32, y: i32, s: &str, px: u16, color: Color) -> DrawItem {
    DrawItem::Text {
        pos: WorldPos::from_units(Fx(x << 16), Fx(y << 16)),
        text: s.to_string(),
        font: FontId::DEFAULT,
        px,
        color,
        align: Align::Left,
        max_width: None,
        layer: 100,
    }
}

fn fill(x: i32, y: i32, w: i32, h: i32, color: Rgba) -> DrawItem {
    let half = Vec2Fx::new(Fx(w << 15), Fx(h << 15));
    DrawItem::Fill {
        center: WorldPos::from_units(Fx(x << 16).add(half.x), Fx(y << 16).add(half.y)),
        half,
        shape: game::FillShape::Rect,
        color,
        layer: 100,
    }
}

fn width(s: &str, px: u16) -> i32 {
    let font = FontId::DEFAULT.font().size(px).unwrap();
    (game::text::measure(font, s).0 + 65535) >> 16
}

fn line_height(px: u16) -> i32 {
    let font = FontId::DEFAULT.font().size(px).unwrap();
    (font.line_height.raw() + 65535) >> 16
}

/// Whether a 1 pixel high fill of `color` starts at `(x, y)`.
fn strip_at(items: &[DrawItem], x: i32, y: i32, color: Rgba) -> bool {
    items.iter().any(|i| match i {
        DrawItem::Fill {
            center,
            half,
            color: c,
            ..
        } => {
            let at = WorldPos::default().delta_to(*center);
            *c == color
                && half.y == Fx(1 << 15)
                && at.x.add(Fx(-half.x.raw())) == Fx(x << 16)
                && at.y.add(Fx(-half.y.raw())) == Fx(y << 16)
        }
        _ => false,
    })
}

fn texts(items: &[DrawItem]) -> Vec<(String, u16)> {
    items
        .iter()
        .filter_map(|i| match i {
            DrawItem::Text { text, px, .. } => Some((text.clone(), *px)),
            _ => None,
        })
        .collect()
}

fn rect(out: &Layout, id: WidgetId) -> [i32; 4] {
    out.rect(id).unwrap().to_px()
}

#[test]
fn text_colours_are_the_nearest_palette_colours() {
    assert_eq!(text_color(color("text")), Color::White);
    assert_eq!(text_color(color("disabled_text")), Color::Gray);
    assert_eq!(text_color(Rgba::new(240, 60, 60, 255)), Color::Red);
    assert_eq!(text_color(Rgba::new(255, 255, 255, 0)), Color::Clear);
}

#[test]
fn buttons_centre_their_label_and_labels_start_top_left() {
    let (tree, out, items) = drawn(&screen("title"));
    // Play has the focus; Settings is drawn in the normal state.
    let [x, y, w, h] = rect(&out, SETTINGS);
    let (tw, line) = (width("Settings", 24), line_height(24));
    let label = text(
        x + (w - tw) / 2,
        y + (h - line) / 2,
        "Settings",
        24,
        Color::White,
    );
    let at = items
        .iter()
        .position(|i| *i == label)
        .expect("Settings centred");
    // The button's fill and its four border strips come just before its label.
    assert_eq!(items[at - 5], fill(x, y, w, h, color("control")));
    let heading = tree
        .widgets()
        .iter()
        .position(|w| w.class == Some("heading"))
        .unwrap();
    let [hx, hy, ..] = out.rect_at(heading).to_px();
    assert!(items.contains(&text(hx, hy, "Lantern Tactics", 32, Color::White)));
    assert_eq!(
        texts(&items),
        [
            ("Lantern Tactics", 32),
            ("Welcome back, Ada", 24),
            ("Play", 24),
            ("Settings", 24),
            ("Inventory", 24),
            ("Change name", 24),
            ("Quit", 24),
        ]
        .map(|(s, px)| (s.to_string(), px))
    );
}

#[test]
fn disabled_buttons_draw_dim_text_and_a_thin_border() {
    let (_, out, items) = drawn(&screen("tactics"));
    let [x, y, w, h] = rect(&out, SKILL);
    let at = items
        .iter()
        .position(|i| *i == fill(x, y, w, h, color("disabled")))
        .expect("the disabled fill");
    assert_eq!(items[at + 1], fill(x, y, w, 1, color("edge")));
    let skill = items[at + 5].clone();
    let DrawItem::Text { text, color, .. } = skill else {
        panic!("the label follows the border")
    };
    assert_eq!((text.as_str(), color), ("Skill", Color::Gray));
}

#[test]
fn toggles_draw_a_box_and_a_mark_when_on() {
    let off = screen("settings_sound");
    let on = ShowState {
        muted: true,
        ..off.clone()
    };
    let (_, out, off_items) = drawn(&off);
    let (_, _, on_items) = drawn(&on);
    let [x, y, _, h] = rect(&out, MUTE);
    let c = [x + 8, y + 8, h - 16];
    let mark_box = [c[0], c[1] + (c[2] - 32) / 2];
    let boxed = fill(mark_box[0], mark_box[1], 32, 32, color("control"));
    let mark = fill(mark_box[0] + 8, mark_box[1] + 8, 16, 16, color("text"));
    assert!(off_items.contains(&boxed) && on_items.contains(&boxed));
    assert!(!off_items.contains(&mark));
    assert!(on_items.contains(&mark));
    assert_eq!(on_items.len(), off_items.len() + 1);
    let label = |items: &[DrawItem]| {
        items.iter().any(|i| {
            matches!(i, DrawItem::Text { pos, text, .. }
                if text == "Mute" && *pos == WorldPos::from_units(Fx((c[0] + 44) << 16), pos.local[1]))
        })
    };
    assert!(label(&off_items) && label(&on_items));
}

#[test]
fn progress_fills_its_value_and_images_draw_their_sprites() {
    let mut state = screen("tactics");
    state.hp = 16384;
    let (tree, out, items) = drawn(&state);
    let bar = tree
        .widgets()
        .iter()
        .position(|w| w.role == game::widget::Role::Progress)
        .unwrap();
    let [x, y, w, h] = out.rect_at(bar).to_px();
    assert_eq!([w, h], [120, 12]);
    let at = items
        .iter()
        .position(|i| *i == fill(x, y, w, h, color("track")))
        .expect("the track");
    assert_eq!(items[at + 5], fill(x + 2, y + 2, 29, 8, color("accent")));
    let sprites: Vec<_> = items
        .iter()
        .filter_map(|i| match i {
            DrawItem::Sprite { sprite, half, .. } => Some((sprite.name(), *half)),
            _ => None,
        })
        .collect();
    let half = Vec2Fx::new(Fx::from_int(16), Fx::from_int(16));
    let want = ["sword", "shield", "gem", "potion"].map(|n| (n, half));
    assert_eq!(sprites, want);
}

#[test]
fn rich_text_draws_runs_in_their_colours_and_boxed_prompts() {
    let (tree, out, items) = drawn(&screen("settings_controls"));
    let rich = tree
        .widgets()
        .iter()
        .position(|w| w.role == game::widget::Role::Rich)
        .unwrap();
    let [x, y, ..] = out.rect_at(rich).to_px();
    let all = texts(&items);
    let want = [
        ("Press ", 24),
        ("Enter", 20),
        (" to choose, ", 24),
        ("Esc", 20),
        (" to go back", 24),
    ];
    let skip = all.iter().position(|t| t.0 == "Press ").unwrap();
    assert_eq!(
        &all[skip..skip + 5],
        &want.map(|(s, p)| (s.to_string(), p))[..]
    );
    assert!(items.contains(&text(x, y, "Press ", 24, Color::White)));
    let accent = text_color(color("accent"));
    let chosen = items.iter().any(
        |i| matches!(i, DrawItem::Text { text, color, .. } if text == " to choose, " && *color == accent),
    );
    assert!(chosen, "the accent run keeps its colour role");
    // Each prompt is boxed: a 1 pixel border as tall as the line, its label 8 in from the box's left.
    let runs = &out.text(rich).unwrap().runs;
    assert!(matches!(&runs[1].kind, ui::RunKind::Prompt { label } if label == "Enter"));
    let box_x = x + (runs[1].x >> 16) as i32;
    assert!(strip_at(&items, box_x, y, color("text")), "Enter's box");
}
