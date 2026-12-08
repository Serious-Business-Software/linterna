//! Conformance test 12 of the UI toolkit contract (Fixed rule 13 and the Clarifications' text controls): labels
//! measure and wrap exactly as `game::text::layout` does, `max_lines` ends the last line with "...", text controls
//! take their frozen sizes, and overflow and font size warnings come once each.

use fixed::Fx;
use game::WidgetId;
use game::text::{Align, FontId, FontSize, measure};
use game::widget::{Anchor, Node, Place, Size, UiTree, t};
use ui::{ELLIPSIS, Layout, Strings, TextScale, Theme, UiEnv, UiView, UiWarning, layout};

const LONG: &str = "The lantern gutters as the tunnel narrows, and something ahead is breathing.";
const PLAY: WidgetId = WidgetId::of("play", 0);

fn lay_env(env: &UiEnv, f: impl FnOnce(&mut Node)) -> (UiTree, Layout, Vec<UiWarning>) {
    let mut tree = UiTree::default();
    tree.screen(WidgetId::of("root", 0), Place::screen(Anchor::TopLeft), f);
    let strings = Strings::new(None, &env.locale);
    let (out, warnings) = layout(
        &tree,
        &Theme::default(),
        env,
        &strings,
        &UiView::new(),
        None,
    );
    (tree, out, warnings)
}

fn lay(f: impl FnOnce(&mut Node)) -> (Layout, Vec<UiWarning>) {
    let (_, out, warnings) = lay_env(&UiEnv::headless(), f);
    (out, warnings)
}

fn body() -> &'static FontSize {
    FontId::DEFAULT.font().size(24).unwrap()
}

/// Whole pixels, rounded up.
fn up(raw: i64) -> i32 {
    ((raw + 65535) >> 16) as i32
}

fn width(text: &str) -> i32 {
    up(i64::from(measure(body(), text).0))
}

fn line_height(lines: usize) -> i32 {
    up(i64::from(body().line_height.0) * lines as i64)
}

/// The lines `game::text::layout` makes of `text` at `w` pixels.
fn reference_lines(text: &str, w: i32) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let laid = game::text::layout(body(), text, Some(Fx::from_int(w)), Align::Left);
    let lines = laid.lines.iter();
    lines
        .map(|l| chars[l.start..l.end].iter().collect())
        .collect()
}

#[test]
fn a_label_measures_its_text_at_the_body_size() {
    let (out, warnings) = lay(|n| {
        n.label("Start a new game");
    });
    assert_eq!(warnings, []);
    let text = out.text(1).unwrap();
    assert_eq!(
        (text.px, text.lines.clone()),
        (24, vec!["Start a new game".to_string()])
    );
    let w = width("Start a new game");
    assert_eq!(out.rect_at(1).to_px(), [0, 0, w, line_height(1)]);
}

#[test]
fn labels_wrap_like_game_text_at_the_width_they_are_given() {
    for w in [120, 200, 333, 1000] {
        let (out, warnings) = lay(|n| {
            n.column(|n| {
                n.label(LONG);
            })
            .width(Size::Px(w as u16));
        });
        assert_eq!(warnings, []);
        let lines = reference_lines(LONG, w);
        assert_eq!(out.text(2).unwrap().lines, lines, "at {w}");
        let widest = lines.iter().map(|l| width(l)).max().unwrap();
        assert_eq!(
            out.rect_at(2).to_px(),
            [0, 0, widest, line_height(lines.len())]
        );
    }
}

#[test]
fn max_lines_ends_the_last_line_with_an_ellipsis() {
    let (out, warnings) = lay(|n| {
        n.column(|n| {
            n.label(LONG).max_lines(2);
            n.label("Short enough").max_lines(1);
        })
        .width(Size::Px(200));
    });
    assert_eq!(warnings, []);
    let full = reference_lines(LONG, 200);
    let lines = &out.text(2).unwrap().lines;
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0], full[0]);
    let last = lines[1].strip_suffix(ELLIPSIS).unwrap();
    assert!(full[1].starts_with(last) && !last.ends_with(' '));
    assert!(width(&lines[1]) <= 200);
    if let Some(next) = full[1].get(..last.len() + 1) {
        let longer = format!("{}{ELLIPSIS}", next.trim_end());
        assert!(width(&longer) > 200, "cut back no further than needed");
    }
    assert_eq!(out.rect_at(2).to_px()[3], line_height(2));
    assert_eq!(
        out.text(3).unwrap().lines,
        ["Short enough"],
        "text that fits is untouched"
    );
}

#[test]
fn text_controls_take_their_frozen_sizes() {
    let range = game::widget::SliderRange {
        min: Fx::ZERO,
        max: Fx::ONE,
        step: Fx::ONE,
    };
    let (out, warnings) = lay(|n| {
        n.column(|n| {
            n.button(PLAY, "Go");
            n.button(WidgetId::of("long", 0), "Return to the title screen");
            n.toggle(WidgetId::of("mute", 0), "Mute", true);
            n.slider(WidgetId::of("vol", 0), "Volume", Fx::ZERO, range);
            n.tabs(
                WidgetId::of("tabs", 0),
                &["Sound".into(), "Controls".into()],
                0,
            );
            n.text_field(WidgetId::of("name", 0), "Ash", 16);
        });
    });
    assert_eq!(warnings, []);
    let line = line_height(1);
    let size = |i: usize| {
        let [_, _, w, h] = out.rect_at(i).to_px();
        [w, h]
    };
    assert_eq!(size(2), [96, 48.max(line + 24)], "the minimum button");
    let long = width("Return to the title screen") + 48;
    assert_eq!(size(3), [long, 48.max(line + 24)]);
    assert_eq!(
        size(4),
        [44 + width("Mute") + 16, 48.max(32.max(line) + 16)]
    );
    assert_eq!(size(5), [240 + 16, 48.max(line + 40 + 16)]);
    let tabs = width("Sound") + width("Controls") + 80 + 4;
    assert_eq!(size(6), [tabs, (line + 20).max(48) + 4]);
    assert_eq!(size(7), [320 + 24, 48.max(line + 24)]);
    assert_eq!(out.text(6).unwrap().lines, ["Sound", "Controls"]);
    assert_eq!(out.text(7).unwrap().lines, ["Ash"]);
}

#[test]
fn overflow_is_reported_once_per_widget() {
    let (out, warnings) = lay(|n| {
        n.column(|n| {
            n.label(LONG).width(Size::Px(200)).height(Size::Px(30));
            n.button(PLAY, t("menu.play"))
                .width(Size::Px(100))
                .height(Size::Px(30));
            n.row(|n| {
                n.spacer().width(Size::Px(100));
                n.spacer().width(Size::Px(100));
            })
            .width(Size::Px(150));
            n.label("Fits").width(Size::Px(200));
        });
    });
    let overflows = [
        UiWarning::Overflow { id: None, key: "" },
        UiWarning::Overflow {
            id: Some(PLAY),
            key: "menu.play",
        },
    ];
    assert_eq!(
        warnings, overflows,
        "the label, the button; the row repeats the label's key once"
    );
    let inside = reference_lines("[missing: menu.play]", 100 - 48);
    assert_eq!(
        out.text(3).unwrap().lines,
        inside,
        "wrapped inside the padding"
    );
    assert_eq!(out.rect_at(2).to_px()[2..], [200, 30], "a fixed size holds");
}

#[test]
fn a_row_overflows_on_its_main_axis() {
    let (_, warnings) = lay(|n| {
        n.row(|n| {
            n.spacer().width(Size::Px(100));
            n.spacer().width(Size::Px(100));
        })
        .width(Size::Px(150));
        n.row(|n| {
            n.spacer().width(Size::Px(100));
        })
        .width(Size::Px(150));
    });
    assert_eq!(warnings, [UiWarning::Overflow { id: None, key: "" }]);
}

#[test]
fn a_scaled_size_that_is_not_packed_warns_once() {
    let env = UiEnv {
        text_scale: TextScale::P125,
        ..UiEnv::headless()
    };
    let (tree, out, warnings) = lay_env(&env, |n| {
        n.label("One");
        n.label("Two");
        n.label("Big").class("title");
    });
    let sizes = [
        UiWarning::FontSize {
            wanted: 30,
            used: 24,
        },
        UiWarning::FontSize {
            wanted: 60,
            used: 48,
        },
    ];
    assert_eq!(warnings, sizes);
    let px: Vec<u16> = (1..tree.widgets().len())
        .map(|i| out.text(i).unwrap().px)
        .collect();
    assert_eq!(px, [24, 24, 48]);
    let env = UiEnv {
        text_scale: TextScale::P200,
        ..UiEnv::headless()
    };
    let (_, out, warnings) = lay_env(&env, |n| {
        n.label("One");
    });
    assert_eq!((warnings, out.text(1).unwrap().px), (vec![], 48));
}
