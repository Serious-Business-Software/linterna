//! Fixed rule 13's size choice and the default theme's frozen text styles (Clarifications): the packed size
//! ladder at each text scale, colours, and theme files read with their errors located.

use game::Rgba;
use ui::{Contrast, TextScale, Theme, packed_px};

const SCALES: [TextScale; 4] = [
    TextScale::P100,
    TextScale::P125,
    TextScale::P150,
    TextScale::P200,
];

#[test]
fn packed_sizes_round_down_to_the_ladder() {
    let cases = [
        (10, 12),
        (12, 12),
        (13, 12),
        (30, 24),
        (36, 32),
        (60, 48),
        (64, 64),
        (100, 64),
    ];
    for (wanted, used) in cases {
        assert_eq!(packed_px(wanted), used, "{wanted}");
    }
}

#[test]
fn default_text_styles_scale_then_snap_to_packed_sizes() {
    let theme = Theme::default();
    let want: [(&str, [u16; 4], [u16; 4]); 4] = [
        ("small", [20, 25, 30, 40], [20, 24, 24, 40]),
        ("body", [24, 30, 36, 48], [24, 24, 32, 48]),
        ("heading", [32, 40, 48, 64], [32, 40, 48, 64]),
        ("title", [48, 60, 72, 96], [48, 48, 64, 64]),
    ];
    for (style, scaled, used) in want {
        for (i, scale) in SCALES.into_iter().enumerate() {
            assert_eq!(
                theme.scaled_px(style, scale),
                scaled[i],
                "{style} {scale:?}"
            );
            assert_eq!(theme.text_px(style, scale), used[i], "{style} {scale:?}");
        }
    }
    assert_eq!(theme.scaled_px("no-such-style", TextScale::P100), 24);
    assert_eq!(theme.text_style(Some("heading")), "heading");
    assert_eq!(theme.text_style(Some("small")), "small");
    assert_eq!(theme.text_style(Some("danger")), "body");
    assert_eq!(theme.text_style(None), "body");
}

#[test]
fn theme_files_parse_with_located_errors() {
    let ok = r##"{"colors": {"text": "#ffffff", "background": "#000000"}, "text": {"body": 20}}"##;
    let theme = Theme::from_json("mine.json", ok, None).unwrap();
    assert_eq!(theme.text_px("body", TextScale::P100), 20);
    assert_eq!(theme.text_px("body", TextScale::P150), 24);

    let unknown = "{\n  \"colours\": {}\n}";
    let e = Theme::from_json("mine.json", unknown, None).unwrap_err();
    assert_eq!((e.file.as_str(), e.line), ("mine.json", Some(2)));
    assert!(e.message.contains("unknown field `colours`"), "{e}");

    let bad = r##"{"colors": {"text": "white"}}"##;
    let e = Theme::from_json("mine.json", bad, None).unwrap_err();
    assert_eq!(e.pointer, "/colors/text");
    assert!(e.to_string().starts_with("mine.json:"), "{e}");

    let syntax = Theme::from_json("mine.json", "{", None).unwrap_err();
    assert_eq!(syntax.line, Some(1));

    let c = |name: &str, contrast| theme.color(name, contrast);
    assert_eq!(
        c("#11223380", Contrast::Normal),
        Some(Rgba::new(0x11, 0x22, 0x33, 0x80))
    );
    assert_eq!(
        c("text", Contrast::High),
        Some(Rgba::new(255, 255, 255, 255))
    );
    assert_eq!(c("nope", Contrast::Normal), None);
    let default = Theme::default();
    assert_eq!(
        default.color("background", Contrast::High),
        Some(Rgba::new(0, 0, 0, 255))
    );
    assert_eq!(
        default.focus_color(Contrast::High),
        Rgba::new(255, 255, 0, 255)
    );

    let schema = serde_json::to_value(Theme::schema()).unwrap();
    let props = &schema["properties"];
    for key in ["colors", "text", "focus", "styles", "high_contrast"] {
        assert!(props.get(key).is_some(), "schema lacks {key}");
    }
}
