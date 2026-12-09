//! Conformance test 18 of the UI toolkit contract: the theme schema; unknown fields, bad colours, unknown colour
//! names, missing sprites and contrast failures as `ThemeError`s with file, pointer, line and column; and the
//! startup fallback to the default theme.

use game::widget::Role;
use game::{Atlas, AtlasRect, AtlasSprite};
use ui::{Contrast, Theme, ThemeError, WidgetState};

static RECTS: [AtlasRect; 1] = [AtlasRect::new(0, 0, 0, 24, 24)];
static SPRITES: [AtlasSprite; 1] = [AtlasSprite::new("panel", 0, 1)];
static ATLAS: Atlas = Atlas {
    pages: &[],
    rects: &RECTS,
    sprites: &SPRITES,
};

fn err(json: &str) -> ThemeError {
    Theme::from_json("ui.json", json, Some(&ATLAS)).unwrap_err()
}

fn at(e: &ThemeError) -> (&str, Option<u32>, Option<u32>) {
    (e.pointer.as_str(), e.line, e.column)
}

const BASE: &str = r##""colors": {"text": "#ffffff", "background": "#000000", "box": "#202020"}"##;

#[test]
fn the_schema_describes_every_section_and_style_field() {
    let schema = serde_json::to_string(&Theme::schema()).unwrap();
    for word in [
        "colors",
        "text",
        "focus",
        "styles",
        "high_contrast",
        "normal",
        "hovered",
        "focused",
    ] {
        assert!(schema.contains(&format!("\"{word}\"")), "{word}");
    }
    for word in [
        "pressed",
        "disabled",
        "selected",
        "checked",
        "fill",
        "sprite",
        "border_width",
        "padding",
    ] {
        assert!(schema.contains(&format!("\"{word}\"")), "{word}");
    }
}

#[test]
fn unknown_fields_name_their_pointer_line_and_column() {
    let json = "{\n  \"styles\": {\n    \"button\": {\n      \"normal\": { \"colour\": \"text\" }\n    }\n  }\n}";
    let e = err(json);
    assert_eq!(at(&e), ("/styles/button/normal/colour", Some(4), Some(26)));
    assert!(e.message.contains("unknown field `colour`"), "{e}");
    let e = err("{\"high_contrast\": {\"styles\": {}, \"oops\": 1}}");
    assert_eq!(e.pointer, "/high_contrast/oops");
}

#[test]
fn bad_values_and_names_point_at_the_value() {
    let e = err("{\n  \"colors\": {\n    \"text\": \"#ff00\"\n  }\n}");
    assert_eq!(at(&e), ("/colors/text", Some(3), Some(5)));
    assert!(e.message.contains("#rrggbb"), "{e}");
    assert_eq!(
        e.to_string(),
        format!("ui.json:3:5: /colors/text: {}", e.message)
    );

    let json = format!(r#"{{{BASE}, "styles": {{"button": {{"focused": {{"fill": "teal"}}}}}}}}"#);
    let e = err(&json);
    assert_eq!(e.pointer, "/styles/button/focused/fill");
    assert!(e.message.contains("\"teal\""), "{e}");
    assert_eq!(e.line, Some(1));

    let json = format!(r#"{{{BASE}, "focus": "nope"}}"#);
    assert_eq!(err(&json).pointer, "/focus");
    let json = format!(r#"{{{BASE}, "text": {{"body": 0}}}}"#);
    assert_eq!(err(&json).pointer, "/text/body");
    let json = format!(r#"{{{BASE}, "high_contrast": {{"colors": {{"text": "white"}}}}}}"#);
    assert_eq!(err(&json).pointer, "/high_contrast/colors/text");
}

#[test]
fn sprites_resolve_in_the_atlas_when_one_is_given() {
    let ok = format!(r#"{{{BASE}, "styles": {{".panel": {{"normal": {{"sprite": "panel"}}}}}}}}"#);
    assert!(Theme::from_json("ui.json", &ok, Some(&ATLAS)).is_ok());
    let bad = ok.replace("\"panel\"}", "\"frame\"}");
    let e = err(&bad);
    assert_eq!(e.pointer, "/styles/.panel/normal/sprite");
    assert!(e.message.contains("\"frame\""), "{e}");
    let unchecked = Theme::from_json("ui.json", &bad, None).unwrap();
    let style = unchecked.style(
        Role::Column,
        Some("panel"),
        WidgetState::Normal,
        Contrast::Normal,
    );
    assert_eq!(style.sprite.as_deref(), Some("frame"));
}

#[test]
fn contrast_failures_point_at_the_style_that_fails() {
    let grey = r##""colors": {"text": "#777777", "background": "#000000", "box": "#808080"}"##;
    let json = format!(r#"{{{grey}, "styles": {{"button": {{"normal": {{"fill": "box"}}}}}}}}"#);
    let e = err(&json);
    assert_eq!(e.pointer, "/styles/button/normal");
    assert!(
        e.message.contains("contrast of text #777777 on #808080"),
        "{e}"
    );

    let json = format!(
        r#"{{{BASE}, "styles": {{"button": {{"pressed": {{"fill": "box"}}}}, "button.quiet": {{"pressed": {{"text": "box"}}}}}}}}"#
    );
    assert_eq!(err(&json).pointer, "/styles/button.quiet/pressed");

    let edge = format!(
        r#"{{{BASE}, "styles": {{"slot": {{"normal": {{"border": "box", "border_width": 2}}}}}}}}"#
    );
    let e = err(&edge);
    assert_eq!(e.pointer, "/styles/slot/normal");
    assert!(e.message.contains("the edge"), "{e}");
    let thin = edge.replace("\"border_width\": 2", "\"border_width\": 0");
    assert!(
        Theme::from_json("ui.json", &thin, None).is_ok(),
        "no edge drawn"
    );

    let ring = format!(r#"{{{BASE}, "focus": "box"}}"#);
    assert_eq!(err(&ring).pointer, "/focus");

    let high = format!(
        r##"{{{BASE}, "styles": {{"label": {{"normal": {{"text": "text"}}}}}}, "high_contrast": {{"colors": {{"text": "#101010"}}, "styles": {{"label": {{}}}}}}}}"##
    );
    let e = err(&high);
    assert_eq!(e.pointer, "/high_contrast/styles/label/normal");
}

#[test]
fn startup_falls_back_to_the_default_theme() {
    let (theme, error) = Theme::load("ui.json", "{\"colors\": 3}", None);
    let error = error.expect("an invalid file is reported");
    assert_eq!((error.file.as_str(), error.line), ("ui.json", Some(1)));
    let default = Theme::default();
    for state in WidgetState::ALL {
        let mine = theme.style(Role::Button, None, state, Contrast::Normal);
        assert_eq!(
            mine,
            default.style(Role::Button, None, state, Contrast::Normal)
        );
    }
    let (good, none) = Theme::load("ui.json", &format!("{{{BASE}}}"), None);
    assert!(none.is_none());
    assert_eq!(
        good.color("box", Contrast::Normal),
        Some(game::Rgba::new(32, 32, 32, 255))
    );
}
