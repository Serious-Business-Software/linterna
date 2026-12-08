//! Theme errors carry a JSON pointer, a line and a column (Fixed rule 15, the error table): parse errors of
//! unknown fields name the field's pointer, and validation errors name the line and column of their value.

use ui::Theme;

#[test]
fn unknown_fields_name_their_pointer_line_and_column() {
    let json = "{\n  \"styles\": {\n    \"button\": {\n      \"normal\": { \"colour\": \"text\" }\n    }\n  }\n}";
    let e = Theme::from_json("ui.json", json, None).unwrap_err();
    assert_eq!(e.pointer, "/styles/button/normal/colour");
    assert_eq!(e.line, Some(4));
    assert!(e.message.contains("unknown field `colour`"), "{e}");
    let e = Theme::from_json(
        "ui.json",
        "{\"high_contrast\": {\"styles\": {}, \"oops\": 1}}",
        None,
    );
    assert_eq!(e.unwrap_err().pointer, "/high_contrast/oops");
    let e = Theme::from_json("ui.json", "{\"text\": {\"body\": \"big\"}}", None).unwrap_err();
    assert_eq!(e.pointer, "/text/body");
}

#[test]
fn bad_colours_name_the_line_and_column_of_their_value() {
    let json = "{\n  \"colors\": {\n    \"text\": \"#ffffff\",\n    \"edge\": \"#ff00\"\n  }\n}";
    let e = Theme::from_json("ui.json", json, None).unwrap_err();
    assert_eq!(
        (e.pointer.as_str(), e.line, e.column),
        ("/colors/edge", Some(4), Some(5))
    );
    assert_eq!(
        e.to_string(),
        format!("ui.json:4:5: /colors/edge: {}", e.message)
    );
    let json = "{\"high_contrast\": {\"colors\": {\"text\": \"white\"}}}";
    let e = Theme::from_json("ui.json", json, None).unwrap_err();
    assert_eq!(
        (e.pointer.as_str(), e.line, e.column),
        ("/high_contrast/colors/text", Some(1), Some(31))
    );
}

#[test]
fn syntax_errors_have_a_line_and_no_pointer() {
    let e = Theme::from_json("ui.json", "{\n  \"colors\": {,}\n}", None).unwrap_err();
    assert_eq!((e.pointer.as_str(), e.line), ("", Some(2)));
}
