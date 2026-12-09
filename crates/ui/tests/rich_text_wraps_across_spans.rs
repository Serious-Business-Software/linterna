//! Conformance test 13 of the UI toolkit contract (Fixed rule 13 and the Clarifications' rich text): spans wrap
//! together greedily at spaces, icons (a square as tall as the line) and prompts (`small` text with 8 on each
//! side) are unbreakable boxes, and each text span keeps its colour role in its own runs.

mod support;

use game::WidgetId;
use game::text::{FontId, FontSize, measure};
use game::widget::{Anchor, Node, Place, PromptControl, Size, Span, TextRef, UiTree, t};
use support::sprite;
use ui::{Layout, Run, RunKind, Strings, Theme, UiEnv, UiView, UiWarning, headless_prompt, layout};

const PX: i64 = 1 << 16;

fn lay(width: Option<u16>, spans: Vec<Span>) -> (Layout, Vec<UiWarning>) {
    let mut tree = UiTree::default();
    tree.screen(
        WidgetId::of("root", 0),
        Place::screen(Anchor::TopLeft),
        |n: &mut Node| {
            let mut col = n.column(|n| {
                n.rich(spans);
            });
            if let Some(w) = width {
                col.width(Size::Px(w));
            }
        },
    );
    let env = UiEnv::headless();
    let strings = Strings::new(None, &env.locale);
    layout(
        &tree,
        &Theme::default(),
        &env,
        &strings,
        &UiView::new(),
        None,
    )
}

fn font(px: u16) -> &'static FontSize {
    FontId::DEFAULT.font().size(px).unwrap()
}

/// The advances of `s` in body text, spaces included.
fn w(s: &str) -> i64 {
    s.chars()
        .map(|c| i64::from(font(24).glyph(c).advance.0))
        .sum()
}

fn line() -> i64 {
    i64::from(font(24).line_height.0)
}

fn prompt_w(c: PromptControl) -> i64 {
    i64::from(measure(font(20), &headless_prompt(c)).0) + 16 * PX
}

fn up(raw: i64) -> i32 {
    ((raw + PX - 1) / PX) as i32
}

fn text(s: &str, color: Option<&'static str>) -> Span {
    Span::Text {
        text: TextRef::from(s),
        color,
    }
}

fn run(line: u16, x: i64, w: i64, kind: RunKind) -> Run {
    Run { line, x, w, kind }
}

fn txt(s: &str, color: Option<&'static str>) -> RunKind {
    RunKind::Text {
        text: s.to_string(),
        color,
    }
}

fn door() -> Vec<Span> {
    vec![
        text("Press ", None),
        Span::Prompt(PromptControl::Confirm),
        text(" to open the ", None),
        text("iron door", Some("accent")),
        text(".", None),
        Span::Icon {
            sprite: sprite("coin"),
            frame: 0,
        },
    ]
}

fn enter() -> RunKind {
    RunKind::Prompt {
        label: "Enter".to_string(),
    }
}

#[test]
fn one_line_keeps_every_span_in_order() {
    let (out, warnings) = lay(None, door());
    assert_eq!(warnings, []);
    let coin = RunKind::Icon {
        sprite: sprite("coin"),
        frame: 0,
    };
    let p = prompt_w(PromptControl::Confirm);
    let x = [w("Press "), p, w(" to open the "), w("iron door"), w(".")];
    let at = |n: usize| x[..n].iter().sum::<i64>();
    let runs = [
        run(0, 0, x[0], txt("Press ", None)),
        run(0, at(1), x[1], enter()),
        run(0, at(2), x[2], txt(" to open the ", None)),
        run(0, at(3), x[3], txt("iron door", Some("accent"))),
        run(0, at(4), x[4], txt(".", None)),
        run(0, at(5), line(), coin),
    ];
    let text = out.text(2).unwrap();
    assert_eq!(text.runs, runs);
    assert_eq!(text.lines, ["Press Enter to open the iron door."]);
    assert_eq!(text.px, 24);
    assert_eq!(
        out.rect_at(2).to_px()[2..],
        [up(at(5) + line()), up(line())]
    );
}

#[test]
fn lines_break_at_spaces_across_spans() {
    let first = w("Press ") + prompt_w(PromptControl::Confirm) + w(" to open");
    let (out, warnings) = lay(Some(up(first) as u16), door());
    assert_eq!(warnings, []);
    let text = out.text(2).unwrap();
    assert_eq!(text.lines, ["Press Enter to open", "the iron door."]);
    let second: Vec<_> = text.runs.iter().filter(|r| r.line == 1).cloned().collect();
    let x = [w("the "), w("iron door"), w(".")];
    assert_eq!(
        second[0],
        run(1, 0, x[0], txt("the ", None)),
        "the break's space is dropped"
    );
    assert_eq!(
        second[1],
        run(1, x[0], x[1], txt("iron door", Some("accent")))
    );
    assert_eq!(second[2], run(1, x[0] + x[1], x[2], txt(".", None)));
    assert!(
        matches!(second[3].kind, RunKind::Icon { .. }),
        "the icon sticks to its word"
    );
    assert_eq!(
        text.runs[2],
        run(0, text.runs[2].x, w(" to open"), txt(" to open", None))
    );
    assert_eq!(out.rect_at(2).to_px()[3], up(line() * 2));
}

#[test]
fn boxes_never_break_and_a_wide_group_overflows() {
    let spans = vec![
        text("A", None),
        Span::Icon {
            sprite: sprite("gem"),
            frame: 0,
        },
        text("B C", None),
    ];
    let (out, warnings) = lay(Some(1), spans);
    assert_eq!(warnings, [UiWarning::Overflow { id: None, key: "" }]);
    let text = out.text(2).unwrap();
    assert_eq!(text.lines, ["AB", "C"]);
    let lines: Vec<u16> = text.runs.iter().map(|r| r.line).collect();
    assert_eq!(lines, [0, 0, 0, 1]);
    assert_eq!(
        text.runs[1].w,
        line(),
        "an icon is a square as tall as the line"
    );
}

#[test]
fn prompts_and_newlines_and_keys() {
    let spans = vec![
        Span::Prompt(PromptControl::Back),
        text(" back\nthen ", None),
        Span::Prompt(PromptControl::Button(game::buttons::RUN)),
        Span::Text {
            text: t("hint.run"),
            color: Some("muted"),
        },
    ];
    let (out, warnings) = lay(None, spans);
    assert_eq!(warnings, []);
    let text = out.text(2).unwrap();
    assert_eq!(text.lines, ["Esc back", "then Run[missing: hint.run]"]);
    let last = text.runs.last().unwrap();
    let x = w("then ") + prompt_w(PromptControl::Button(game::buttons::RUN));
    assert_eq!(
        *last,
        run(
            1,
            x,
            w("[missing: hint.run]"),
            txt("[missing: hint.run]", Some("muted"))
        )
    );
    let labels: Vec<String> = [
        PromptControl::Confirm,
        PromptControl::Back,
        PromptControl::NextTab,
        PromptControl::PrevTab,
        PromptControl::Button(game::buttons::ACTION),
        PromptControl::Button(1 << 12),
    ]
    .into_iter()
    .map(headless_prompt)
    .collect();
    assert_eq!(labels, ["Enter", "Esc", "E", "Q", "Action", "Button 4096"]);
}
