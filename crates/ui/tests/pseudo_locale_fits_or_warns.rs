//! Conformance test 17 of the UI toolkit contract: a pseudo-locale lengthens every fixture string by 40 percent;
//! every fixture screen still reports no overflow, a deliberately narrow tree reports exactly its own, and missing
//! keys and right-to-left locales are reported once each.

mod support;

use game::WidgetId;
use game::widget::{Anchor, Place, Size, t};
use game::{Game, UiTree};
use locale::{Catalog, Locale};
use serde_json::Value;
use support::*;
use ui::{Strings, Theme, UiEnv, UiView, UiWarning, layout};

const FILLER: &str =
    " ipsum dolor sit amet consectetur adipiscing elit sed do eiusmod tempor incididunt";

fn tag(s: &str) -> Locale {
    Locale::parse(s).unwrap()
}

/// `s` with 40 percent more characters (rounded up), added as words after it so placeholders stay whole.
fn lengthen(s: &str) -> String {
    let extra = (s.chars().count() * 2).div_ceil(5);
    let filler: String = FILLER.chars().cycle().take(extra).collect();
    format!("{s}{filler}")
}

fn pseudo(v: &Value) -> Value {
    match v {
        Value::String(s) => Value::String(lengthen(s)),
        Value::Object(m) => Value::Object(m.iter().map(|(k, v)| (k.clone(), pseudo(v))).collect()),
        other => other.clone(),
    }
}

/// English, and the pseudo-locale `en-XA` with every English string lengthened.
fn catalog() -> Catalog {
    let mut c = Catalog::new(tag("en"));
    c.load(tag("en"), "en.json", STRINGS_EN).unwrap();
    let long = pseudo(&serde_json::from_str(STRINGS_EN).unwrap());
    c.load(tag("en-XA"), "en-XA.json", &long.to_string())
        .unwrap();
    c
}

#[test]
fn the_pseudo_locale_lengthens_every_string() {
    assert_eq!(lengthen("Play"), "Play i");
    assert_eq!(lengthen("Turn {turn}"), "Turn {turn} ipsu");
    let c = catalog();
    let xa = tag("en-XA");
    let strings = Strings::new(Some(&c), &xa);
    assert_eq!(strings.text(&t("title.settings")), "Settings ips");
    assert_eq!(strings.missing(), Vec::<String>::new());
}

#[test]
fn every_fixture_screen_fits_the_longer_strings() {
    let c = catalog();
    let env = UiEnv {
        locale: tag("en-XA"),
        ..UiEnv::headless()
    };
    for (name, state) in every_screen() {
        let tree = UiTree::of::<Showcase>(&state);
        let strings = Strings::new(Some(&c), &env.locale);
        let camera = Showcase::view(&state);
        let (_, warnings) = layout(
            &tree,
            &Theme::default(),
            &env,
            &strings,
            &UiView::new(),
            Some(&camera),
        );
        assert_eq!(warnings, [], "{name}");
        assert_eq!(strings.warnings(), [], "{name}");
    }
}

#[test]
fn a_narrow_tree_reports_exactly_its_overflow() {
    let c = catalog();
    let narrow = WidgetId::of("narrow", 0);
    let mut tree = UiTree::default();
    tree.screen(
        WidgetId::of("root", 0),
        Place::screen(Anchor::Center),
        |n| {
            n.column(|n| {
                n.button(PLAY, t("title.play"))
                    .width(Size::Px(160))
                    .height(Size::Px(54));
                n.button(narrow, t("title.inventory"))
                    .width(Size::Px(160))
                    .height(Size::Px(54));
                n.label(t("settings.video_note"))
                    .width(Size::Px(240))
                    .max_lines(2);
            });
        },
    );
    for (locale, expected) in [
        ("en", vec![]),
        (
            "en-XA",
            vec![UiWarning::Overflow {
                id: Some(narrow),
                key: "title.inventory",
            }],
        ),
    ] {
        let env = UiEnv {
            locale: tag(locale),
            ..UiEnv::headless()
        };
        let strings = Strings::new(Some(&c), &env.locale);
        let (out, warnings) = layout(
            &tree,
            &Theme::default(),
            &env,
            &strings,
            &UiView::new(),
            None,
        );
        assert_eq!(warnings, expected, "{locale}");
        assert!(
            out.text(4).unwrap().lines[1].ends_with(ui::ELLIPSIS),
            "{locale}: cut, not overflowing"
        );
    }
}

#[test]
fn missing_keys_and_right_to_left_are_reported_once() {
    let c = catalog();
    let mut tree = UiTree::default();
    tree.screen(
        WidgetId::of("root", 0),
        Place::screen(Anchor::Center),
        |n| {
            n.label(t("title.play"));
            n.label(t("nowhere.to_be_found"));
            n.button(PLAY, t("nowhere.to_be_found"));
        },
    );
    for (locale, rtl) in [("en-XA", false), ("ar", true), ("he-IL", true)] {
        let env = UiEnv {
            locale: tag(locale),
            ..UiEnv::headless()
        };
        let strings = Strings::new(Some(&c), &env.locale);
        let (out, _) = layout(
            &tree,
            &Theme::default(),
            &env,
            &strings,
            &UiView::new(),
            None,
        );
        let mut expected = vec![UiWarning::MissingKey("nowhere.to_be_found".to_string())];
        if rtl {
            expected.push(UiWarning::RtlUnsupported(env.locale.clone()));
        }
        assert_eq!(strings.warnings(), expected, "{locale}");
        assert_eq!(
            out.text(2).unwrap().lines,
            ["[missing: nowhere.to_be_found]"]
        );
        let [x, ..] = out.rect_at(1).to_px();
        let [root_x, ..] = out.rect_at(0).to_px();
        assert_eq!(x, root_x, "{locale}: laid out left to right");
    }
}
