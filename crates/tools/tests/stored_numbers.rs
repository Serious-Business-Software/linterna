//! Conformance test 2 of the on-demand tools contract, shown to stored (rules 3 and 4): exact decimals, rounded once.

use fixed::Fx;
use serde_json::json;
use tools::{Dec, Form, NumberError, Units};

fn dec(text: &str) -> Dec {
    Dec::new(text).unwrap()
}

fn units(form: Form, scale: u32) -> Units {
    Units::new(form, scale).unwrap()
}

/// `value / 10^places` as text, by integers only and without trimming.
fn decimal(value: i128, places: u32) -> String {
    let (sign, abs) = (if value < 0 { "-" } else { "" }, value.unsigned_abs());
    let one = 10u128.pow(places);
    match places {
        0 => format!("{sign}{abs}"),
        _ => format!(
            "{sign}{}.{:0width$}",
            abs / one,
            abs % one,
            width = places as usize
        ),
    }
}

#[test]
fn rounds_once_half_away_from_zero() {
    let int = units(Form::Int, 1);
    for (shown, stored) in [
        ("0.5", 1),
        ("-0.5", -1),
        ("1.5", 2),
        ("2.5", 3),
        ("0.4999999999", 0),
    ] {
        assert_eq!(int.store(&dec(shown)), Ok(json!(stored)), "{shown}");
    }
    // 1.5 / 65536, exactly, and one digit under it.
    let raw = units(Form::FxRaw, 1);
    assert_eq!(raw.store(&dec("0.00002288818359375")).unwrap(), json!(2));
    assert_eq!(raw.store(&dec("-0.00002288818359375")).unwrap(), json!(-2));
    assert_eq!(raw.store(&dec("0.00002288818359374")).unwrap(), json!(1));
    let float = units(Form::Float, 1);
    assert_eq!(
        float.store(&dec("0.0000000005")).unwrap(),
        json!(0.000000001)
    );
    assert_eq!(float.store(&dec("0.00000000049")).unwrap(), json!(0));
    // A third is rounded once, at nine decimals.
    assert_eq!(
        units(Form::Float, 3).store(&dec("1")).unwrap(),
        json!(0.333333333)
    );
}

#[test]
fn text_and_float_are_written_as_the_shortest_decimal() {
    let text = units(Form::FxText, 1);
    for shown in [
        "0", "16", "0.3", "0.48", "0.7", "-0.3", "-12.5", "32767.9", "0.00002",
    ] {
        assert_eq!(text.store(&dec(shown)).unwrap(), json!(shown));
    }
    assert_eq!(text.store(&dec("016.500")).unwrap(), json!("16.5"));
    assert_eq!(text.store(&dec("-0.0")).unwrap(), json!("0"));
    let float = units(Form::Float, 1);
    for (shown, written) in [
        ("16.0", "16"),
        ("0.10", "0.1"),
        ("-2.50", "-2.5"),
        ("0.123456789", "0.123456789"),
    ] {
        assert_eq!(float.store(&dec(shown)).unwrap().to_string(), written);
    }
}

#[test]
fn every_fraction_of_fx_text_reads_back() {
    let text = units(Form::FxText, 1);
    for raw in (0..=65536).chain([i32::MAX, i32::MAX - 1, -1, -65535, -i32::MAX]) {
        // Exactly raw / 65536, which has sixteen decimals. `Fx::parse` would count only nine of them.
        let exact = decimal(i128::from(raw) * 5i128.pow(16), 16);
        let stored = text.store(&dec(&exact)).unwrap();
        let written = stored.as_str().unwrap();
        assert_eq!(Fx::parse(written).unwrap().raw(), raw, "{written}");
        let places = written.split_once('.').map_or(0, |(_, f)| f.len());
        assert!(places <= 5, "{written}");
    }
}

#[test]
fn the_extremes_of_each_form() {
    let cases = [
        (
            Form::Int,
            "-9223372036854775808",
            json!(i64::MIN),
            "-9223372036854775809",
        ),
        (
            Form::Int,
            "18446744073709551615",
            json!(u64::MAX),
            "18446744073709551616",
        ),
        (Form::FxRaw, "-32768", json!(i32::MIN), "-32768.00001"),
        (
            Form::FxRaw,
            "32767.9999847412109375",
            json!(i32::MAX),
            "32768",
        ),
        (
            Form::FxText,
            "-32767.99999",
            json!("-32767.99999"),
            "-32768",
        ),
        (Form::FxText, "32767.99999", json!("32767.99999"), "32768"),
        (
            Form::Float,
            "-9007199254740991",
            json!(-9007199254740991i64),
            "-9007199254740992",
        ),
        (
            Form::Float,
            "9007199254740991",
            json!(9007199254740991i64),
            "9007199254740992",
        ),
    ];
    for (form, shown, stored, past) in cases {
        for scale in [1, 1_000_000] {
            let units = units(form, scale);
            // Moving the point six places is the same as a scale of a million.
            let at = |text: &str| match scale {
                1 => dec(text),
                _ => {
                    let (whole, frac) = text.split_once('.').unwrap_or((text, ""));
                    let frac = format!("{frac:0<6}");
                    dec(&format!("{whole}{}.{}0", &frac[..6], &frac[6..]))
                }
            };
            assert_eq!(units.store(&at(shown)), Ok(stored.clone()), "{form}");
            assert_eq!(units.store(&at(past)), Err(NumberError::OutOfRange(form)));
        }
    }
}

#[test]
fn only_plain_decimals_and_whole_scales_are_taken() {
    for bad in [
        "", "-", ".5", "5.", "+1", "1e3", "1,5", " 1", "0x10", "1.2.3", "--1", "\u{0661}",
    ] {
        assert_eq!(
            Dec::new(bad),
            Err(NumberError::NotDecimal(bad.into())),
            "{bad:?}"
        );
    }
    assert_eq!(
        Dec::new("0.1234567890123456789"),
        Err(NumberError::TooManyDigits)
    );
    assert_eq!(Dec::new(&"9".repeat(40)), Err(NumberError::TooManyDigits));
    assert_eq!(Units::new(Form::Int, 0), Err(NumberError::Scale));
    assert_eq!(Units::new(Form::Int, 1_000_001), Err(NumberError::Scale));
    assert!(Units::new(Form::Int, 1_000_000).is_ok());
}
