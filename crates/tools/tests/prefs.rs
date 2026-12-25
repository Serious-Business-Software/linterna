//! The preferences of every tool's panel (on-demand tools contract, rule 24a).

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use tools::{NumberStyle, Prefs, PrefsWatch, Side};

/// A folder of its own for each call, removed when dropped.
struct Dir(PathBuf);

impl Dir {
    fn new() -> Dir {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("tools-prefs-{}-{n}", std::process::id()));
        std::fs::create_dir_all(dir.join("tools")).unwrap();
        Dir(dir)
    }

    fn write(&self, text: &str) {
        std::fs::write(self.0.join("tools/prefs.json"), text).unwrap();
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn every_field_is_optional() {
    let prefs = Prefs::parse("{}").unwrap();
    assert_eq!(prefs, Prefs::default());
    assert_eq!((prefs.side, prefs.width), (Side::Right, 360));
    assert_eq!((prefs.text_scale, prefs.pause_on_open), (100, false));
    assert_eq!(
        (prefs.number_style, prefs.theme),
        (NumberStyle::Slider, None)
    );

    let one = Prefs::parse(r#"{"width": 500}"#).unwrap();
    let wide = Prefs {
        width: 500,
        ..Prefs::default()
    };
    assert_eq!(one, wide);
}

#[test]
fn reads_and_writes_every_field() {
    let text = r#"{"side": "left", "width": 240, "text_scale": 200, "theme": "looks/dark.json",
        "number_style": "stepper", "pause_on_open": true}"#;
    let prefs = Prefs::parse(text).unwrap();
    assert_eq!((prefs.side, prefs.width), (Side::Left, 240));
    assert_eq!((prefs.text_scale, prefs.pause_on_open), (200, true));
    assert_eq!(prefs.number_style, NumberStyle::Stepper);
    assert_eq!(prefs.theme.as_deref(), Some("looks/dark.json"));
    assert_eq!(Prefs::parse(&prefs.to_json()), Ok(prefs));
    let plain = Prefs::default();
    assert_eq!(Prefs::parse(&plain.to_json()), Ok(plain));
}

#[test]
fn a_bad_value_and_an_unknown_field_are_named() {
    for (text, field) in [
        (r#"{"side": "top"}"#, "side"),
        (r#"{"width": 239}"#, "width"),
        (r#"{"width": 641}"#, "width"),
        (r#"{"width": "wide"}"#, "width"),
        (r#"{"text_scale": 110}"#, "text_scale"),
        (r#"{"theme": ""}"#, "theme"),
        (r#"{"theme": "/etc/theme.json"}"#, "theme"),
        (r#"{"theme": "a/../../theme.json"}"#, "theme"),
        (r#"{"theme": "..\\theme.json"}"#, "theme"),
        (r#"{"number_style": "dial"}"#, "number_style"),
        (r#"{"pause_on_open": 1}"#, "pause_on_open"),
        (r#"{"colour": "red"}"#, "colour"),
        ("[]", "file"),
        ("{", "file"),
    ] {
        let error = Prefs::parse(text).unwrap_err();
        assert_eq!((error.block, error.field.as_str()), (None, field), "{text}");
    }
}

#[test]
fn the_last_good_preferences_stay() {
    let dir = Dir::new();
    let mut watch = PrefsWatch::new(&dir.0);
    assert_eq!(watch.poll(), None, "no file, so the defaults");
    assert_eq!(watch.prefs(), &Prefs::default());

    dir.write(r#"{"width": 480, "theme": "dark.json"}"#);
    assert_eq!(watch.poll(), Some(Ok(())));
    assert_eq!(watch.prefs().width, 480);
    assert_eq!(watch.theme(), Some(dir.0.join("dark.json")));
    assert_eq!(watch.poll(), None, "unchanged");

    dir.write(r#"{"width": 9000}"#);
    let error = watch.poll().unwrap().unwrap_err();
    assert_eq!(error.field, "width");
    assert_eq!(watch.prefs().width, 480);
    assert_eq!(watch.poll(), None, "reported once");

    std::fs::remove_file(dir.0.join("tools/prefs.json")).unwrap();
    assert_eq!(watch.poll(), None);
    assert_eq!(watch.prefs().width, 480);
}
