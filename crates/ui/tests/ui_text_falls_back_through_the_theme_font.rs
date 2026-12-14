//! UI text uses the theme's font chain: labels measure, wrap and draw, and rich text spans measure, with the first
//! font in the chain that has each character, so a star the default font lacks comes from a fallback font.

use game::text::{DEFAULT_FONT, FontAsset, FontId};
use game::widget::{Anchor, Node, Place, Size, Span, TextRef, UiTree};
use game::{DrawItem, DrawList, WidgetId};
use ui::{Layout, RunKind, Strings, TextBox, Theme, UiEnv, UiView, draw, layout};

const PX: i64 = 1 << 16;

/// Only a star, 30 px wide, at the default theme's small and body sizes (20 and 24), and the replacement '#'.
const STARS_JSON: &str = r##"{"name": "stars", "replacement": "#", "atlas": [64, 64], "sizes": [
{"px": 20, "ascent_q16": 1310720, "descent_q16": -262144, "line_height_q16": 1638400, "glyphs": [
[35, 393216, 0, 4, 4, 4, 40, 0],
[9733, 1966080, 0, 18, 20, 18, 0, 0]]},
{"px": 24, "ascent_q16": 1572864, "descent_q16": -327680, "line_height_q16": 1966080, "glyphs": [
[35, 393216, 0, 4, 4, 4, 40, 0],
[9733, 1966080, 0, 20, 24, 20, 0, 0]]}]}"##;

static STARS: FontAsset = FontAsset::new(STARS_JSON, &[]);
const THEN_STARS: &[&FontAsset] = &[&STARS];
const CHAIN: FontId = FontId::new(&DEFAULT_FONT).with_fallbacks(THEN_STARS);

fn theme() -> Theme {
    Theme::default().with_font(CHAIN)
}

fn tree(width: Option<u16>, build: impl Fn(&mut Node)) -> UiTree {
    let mut tree = UiTree::default();
    tree.screen(
        WidgetId::of("root", 0),
        Place::screen(Anchor::TopLeft),
        |n: &mut Node| {
            let mut col = n.column(&build);
            if let Some(w) = width {
                col.width(Size::Px(w));
            }
        },
    );
    tree
}

fn lay(theme: &Theme, tree: &UiTree) -> Layout {
    let env = UiEnv::headless();
    let strings = Strings::new(None, &env.locale);
    layout(tree, theme, &env, &strings, &UiView::new(), None).0
}

fn text_box(laid: &Layout) -> TextBox {
    (0..8)
        .find_map(|i| laid.text(i).cloned())
        .expect("a laid-out text widget")
}

fn up(raw: i64) -> i64 {
    (raw + PX - 1) / PX * PX
}

#[test]
fn the_default_theme_draws_with_the_default_font() {
    assert_eq!(Theme::default().font(), FontId::DEFAULT);
    assert_eq!(theme().font(), CHAIN);
}

#[test]
fn a_label_measures_with_the_fallback_glyph() {
    let label = tree(None, |n| {
        n.label("a\u{2605}b");
    });
    let laid = lay(&theme(), &label);
    let want = CHAIN.measure(24, "a\u{2605}b").unwrap()[0];
    let plain = FontId::DEFAULT.measure(24, "a\u{2605}b").unwrap()[0];
    assert!(want > plain, "the star is wider than the replacement glyph");
    let rect = laid.rect(WidgetId::of("root", 0)).unwrap();
    assert_eq!(i64::from(rect.w.raw()), up(i64::from(want.raw())));
    let default = lay(&Theme::default(), &label);
    let rect = default.rect(WidgetId::of("root", 0)).unwrap();
    assert_eq!(i64::from(rect.w.raw()), up(i64::from(plain.raw())));
}

#[test]
fn a_label_wraps_by_the_fallback_advances() {
    let stars = "\u{2605}\u{2605}\u{2605} \u{2605}\u{2605}\u{2605}";
    let label = tree(Some(120), |n| {
        n.label(stars);
    });
    let lines = text_box(&lay(&theme(), &label)).lines;
    assert_eq!(
        lines,
        vec!["\u{2605}\u{2605}\u{2605}", "\u{2605}\u{2605}\u{2605}"]
    );
    let lines = text_box(&lay(&Theme::default(), &label)).lines;
    assert_eq!(lines, vec![stars], "six replacement glyphs fit on one line");
}

#[test]
fn rich_text_runs_measure_with_the_chain() {
    let rich = tree(None, |n| {
        n.rich(vec![Span::Text {
            text: TextRef::from("\u{2605}\u{2605}"),
            color: None,
        }]);
    });
    let runs = text_box(&lay(&theme(), &rich)).runs;
    assert_eq!(runs.len(), 1);
    assert!(matches!(runs[0].kind, RunKind::Text { .. }));
    assert_eq!(runs[0].w, 60 * PX);
}

#[test]
fn drawn_text_names_the_theme_font() {
    let label = tree(None, |n| {
        n.label("a\u{2605}");
    });
    let theme = theme();
    let laid = lay(&theme, &label);
    let env = UiEnv::headless();
    let strings = Strings::new(None, &env.locale);
    let mut list = DrawList::default();
    draw(
        &label,
        &laid,
        &theme,
        &env,
        &strings,
        &UiView::new(),
        &mut list,
    );
    let fonts: Vec<FontId> = list
        .items()
        .iter()
        .filter_map(|e| match &e.2 {
            DrawItem::Text { font, .. } => Some(*font),
            _ => None,
        })
        .collect();
    assert_eq!(fonts, vec![CHAIN]);
}
