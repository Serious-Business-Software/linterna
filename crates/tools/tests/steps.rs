//! Conformance test 2 of the on-demand tools contract, stored to shown and a slider's steps (rules 3 to 5).

use fixed::{Fx, rand};
use serde_json::{Value, json};
use tools::{Dec, Form, NumberError, Steps, Units};

const FORMS: [Form; 4] = [Form::Int, Form::FxRaw, Form::FxText, Form::Float];

fn dec(text: &str) -> Dec {
    Dec::new(text).unwrap()
}

fn units(form: Form, scale: u32) -> Units {
    Units::new(form, scale).unwrap()
}

fn steps(form: Form, scale: u32, min: &str, max: &str, step: &str) -> Steps {
    Steps::new(units(form, scale), &dec(min), &dec(max), &dec(step)).unwrap()
}

fn refused(
    form: Form,
    scale: u32,
    min: &str,
    max: &str,
    step: &str,
) -> (&'static str, NumberError) {
    Steps::new(units(form, scale), &dec(min), &dec(max), &dec(step)).unwrap_err()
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

/// The same number with no trailing zeros, as a panel shows it.
fn trimmed(text: &str) -> String {
    match text.contains('.') {
        true => text.trim_end_matches('0').trim_end_matches('.').to_string(),
        false => text.to_string(),
    }
}

/// The stored value of `value / 10^places` shown at `scale`, worked out apart from the crate under test.
fn expected(form: Form, scale: u32, value: i128, places: u32) -> Value {
    let den = i128::from(scale) * 10i128.pow(places);
    let away = |num: i128| (num.abs() * 2 + den) / (den * 2) * num.signum();
    match form {
        Form::Int => json!(i64::try_from(away(value)).unwrap()),
        Form::FxRaw => json!(i32::try_from(away(value * 65536)).unwrap()),
        Form::FxText => json!(value * 65536 / den),
        Form::Float => {
            let text = decimal(away(value * 1_000_000_000), 9);
            json!(text.parse::<f64>().unwrap())
        }
    }
}

/// A stored value in a form two equal values share: the raw number for `fx_text`, an `f64` for `float`.
fn comparable(form: Form, stored: &Value) -> Value {
    match form {
        Form::FxText => json!(Fx::parse(stored.as_str().unwrap()).unwrap().raw()),
        Form::Float => json!(stored.as_f64().unwrap()),
        _ => stored.clone(),
    }
}

#[test]
fn every_step_of_seeded_sliders_round_trips() {
    for (f, form) in FORMS.into_iter().enumerate() {
        let mut made = 0;
        let mut total = 0u64;
        for id in 0.. {
            assert!(
                id < 20_000,
                "too few of the seeded sliders are valid for {form}"
            );
            let draw = |stream: u32, below: u32| rand(0x07_01, f as u32, id, stream) % below;
            let places = draw(0, 5);
            let scale = [1, 1, 60, 3, 1000][draw(1, 5) as usize];
            let step = i128::from(draw(2, 400) + 1);
            // One slider in 400 is a long one, so the 10,000 step limit is reached too.
            let count = if id % 400 == 0 {
                10_000
            } else {
                draw(3, 60) + 1
            };
            let min = i128::from(draw(4, 200_000)) - 100_000;
            let max = min + step * i128::from(count);
            let made_steps = Steps::new(
                units(form, scale),
                &dec(&decimal(min, places)),
                &dec(&decimal(max, places)),
                &dec(&decimal(step, places)),
            );
            let slider = match made_steps {
                Ok(slider) => slider,
                Err((_, NumberError::SameValue { .. } | NumberError::OutOfRange(_))) => continue,
                Err(other) => panic!("{other:?}"),
            };
            assert_eq!(slider.last(), count);
            for k in 0..=count {
                let shown = min + step * i128::from(k);
                let stored = slider.value(k);
                assert_eq!(
                    comparable(form, &stored),
                    expected(form, scale, shown, places),
                    "{form} step {k} of {slider:?}"
                );
                assert_eq!(slider.step_of(&stored), Ok(Some(k)), "{form} {slider:?}");
                assert_eq!(
                    slider.show(&stored).unwrap(),
                    trimmed(&decimal(shown, places))
                );
                // Through text and back, as Apply writes it and the next read finds it.
                let text = serde_json::to_string(&stored).unwrap();
                assert_eq!(serde_json::from_str::<Value>(&text).unwrap(), stored);
                total += 1;
            }
            made += 1;
            if made == 1000 {
                break;
            }
        }
        assert!(total > 20_000, "{form}: {total}");
    }
}

#[test]
fn a_step_shows_its_own_text() {
    let slider = steps(Form::FxRaw, 1, "0.1", "1", "0.01");
    assert_eq!(slider.last(), 90);
    assert_eq!(slider.value(38), json!(31457));
    assert_eq!(slider.step_of(&json!(31457)), Ok(Some(38)));
    assert_eq!(slider.show(&json!(31457)).unwrap(), "0.48");
    assert_eq!(slider.text(90), "1");
    let below_zero = steps(Form::Float, 1, "-0.5", "0.5", "0.25");
    let texts: Vec<String> = (0..=4).map(|k| below_zero.text(k)).collect();
    assert_eq!(texts, ["-0.5", "-0.25", "0", "0.25", "0.5"]);
}

#[test]
fn scale_shows_a_per_tick_speed_per_second() {
    let slider = steps(Form::FxRaw, 60, "0", "600", "0.5");
    // 90 a second is 1.5 a tick, 0.5 a second is 65536 / 120 = 546.13 raw.
    assert_eq!(slider.value(180), json!(98304));
    assert_eq!(slider.value(1), json!(546));
    assert_eq!(slider.show(&json!(546)).unwrap(), "0.5");
    // Off a step: 547 * 60 / 65536 = 0.500793457...
    assert_eq!(slider.step_of(&json!(547)), Ok(None));
    assert_eq!(slider.show(&json!(547)).unwrap(), "0.500793");
}

#[test]
fn an_off_step_value_is_left_alone_until_moved() {
    let slider = steps(Form::FxRaw, 1, "0.1", "1", "0.1");
    for (stored, shown) in [
        (json!(27525), "0.419998"),
        (json!(0), "0"),
        (json!(-65536), "-1"),
        (json!(200_000), "3.051758"),
    ] {
        let before = stored.clone();
        assert_eq!(slider.step_of(&stored), Ok(None));
        assert_eq!(slider.show(&stored).unwrap(), shown);
        assert_eq!(stored, before);
    }
    assert_eq!(slider.value(3), json!(26214));
    let float = steps(Form::Float, 1, "0", "1", "0.5");
    assert_eq!(float.step_of(&json!(0.1234565)), Ok(None));
    assert_eq!(float.show(&json!(0.1234565)).unwrap(), "0.123457");
    assert_eq!(float.show(&json!(-0.0000001)).unwrap(), "0");
}

#[test]
fn a_hand_written_fx_text_is_on_the_step_it_names() {
    // `Fx::parse` reads 0.3 as 19660, while the nearest raw value is 19661.
    assert_eq!(Fx::parse("0.3").unwrap().raw(), 19660);
    let slider = steps(Form::FxText, 1, "0", "1", "0.1");
    for k in 0..=10 {
        let text = trimmed(&decimal(k, 1));
        assert_eq!(slider.step_of(&json!(text)), Ok(Some(k as u32)));
        assert_eq!(slider.value(k as u32), json!(text));
    }
    assert_eq!(slider.show(&json!("0.35")).unwrap(), "0.35");
    assert_eq!(slider.show(&json!("0.300")).unwrap(), "0.3");
}

#[test]
fn a_number_with_no_steps_shows_what_was_typed() {
    for form in [Form::FxRaw, Form::FxText, Form::Float] {
        let units = units(form, 1);
        for typed in ["0.48", "0.3", "-7.25", "120"] {
            let stored = units.store(&dec(typed)).unwrap();
            assert_eq!(units.show(&stored).unwrap(), typed, "{form}");
        }
    }
    assert_eq!(units(Form::Int, 60).show(&json!(5)).unwrap(), "300");
    assert_eq!(
        units(Form::Float, 1).show(&json!(0.12345678)).unwrap(),
        "0.123457"
    );
}

#[test]
fn any_json_number_can_be_read_as_a_float() {
    let slider = steps(Form::Float, 1_000_000, "0", "1", "0.5");
    for stored in [
        json!(1e300),
        json!(f64::MAX),
        json!(5e-324),
        json!(u64::MAX),
        json!(i64::MIN),
    ] {
        assert_eq!(slider.step_of(&stored), Ok(None));
        assert!(slider.show(&stored).is_ok());
    }
    assert_eq!(
        slider.show(&json!(1e20)).unwrap(),
        format!("1{}", "0".repeat(26))
    );
    assert_eq!(slider.step_of(&json!(-0.0)), Ok(Some(0)));
    assert_eq!(slider.step_of(&json!(0.0)), Ok(Some(0)));
}

#[test]
fn a_value_the_form_cannot_read_is_an_error() {
    for (form, bad) in [
        (Form::Int, json!(1.0)),
        (Form::Int, json!("1")),
        (Form::FxRaw, json!(0.5)),
        (Form::FxRaw, json!(2147483648u64)),
        (Form::FxText, json!(5)),
        (Form::FxText, json!("1e3")),
        (Form::FxText, json!("32768")),
        (Form::Float, json!("0.5")),
        (Form::Float, json!(null)),
    ] {
        assert_eq!(
            units(form, 1).show(&bad),
            Err(NumberError::Unreadable(form)),
            "{bad}"
        );
    }
}

#[test]
fn sliders_that_cannot_work_are_refused() {
    let raw = Form::FxRaw;
    assert_eq!(
        refused(raw, 1, "1", "1", "0.1"),
        ("max", NumberError::MinNotBelowMax)
    );
    assert_eq!(
        refused(raw, 1, "0", "1", "0"),
        ("step", NumberError::StepNotPositive)
    );
    assert_eq!(
        refused(raw, 1, "0", "1", "-0.1"),
        ("step", NumberError::StepNotPositive)
    );
    assert_eq!(
        refused(raw, 1, "0", "1", "1.1"),
        ("step", NumberError::StepTooLarge)
    );
    assert_eq!(
        refused(raw, 1, "0", "1", "0.00009999"),
        ("step", NumberError::TooManySteps)
    );
    assert_eq!(
        refused(raw, 1, "-40000", "1", "1"),
        ("min", NumberError::OutOfRange(raw))
    );
    assert_eq!(
        refused(raw, 1, "0", "32768", "4"),
        ("max", NumberError::OutOfRange(raw))
    );
    // 0.00001 is under 1/65536, so 0.00002 and 0.00003 can meet.
    let (field, why) = refused(raw, 1, "0", "0.001", "0.00001");
    assert_eq!(field, "step");
    assert!(matches!(why, NumberError::SameValue { .. }), "{why}");
    let (_, why) = refused(Form::Int, 60, "0", "120", "30");
    assert_eq!(
        why,
        NumberError::SameValue {
            below: "30".into(),
            above: "60".into()
        }
    );
    // Nine decimals tell these apart, an f64 this large does not.
    let (_, why) = refused(
        Form::Float,
        1,
        "9007199254740000",
        "9007199254740001",
        "0.25",
    );
    assert!(matches!(why, NumberError::SameValue { .. }), "{why}");
    // A range the step does not divide stops at the last whole step.
    let slider = steps(raw, 1, "0.1", "1", "0.4");
    assert_eq!((slider.last(), slider.text(2).as_str()), (2, "0.9"));
}

#[test]
fn steps_reach_the_extremes_of_each_form() {
    let top = steps(
        Form::Int,
        1,
        "18446744073709551605",
        "18446744073709551615",
        "1",
    );
    assert_eq!(top.step_of(&json!(u64::MAX)), Ok(Some(10)));
    let low = steps(Form::FxRaw, 1, "-32768", "32767", "6.5535");
    assert_eq!((low.last(), low.value(0)), (10_000, json!(i32::MIN)));
}

#[test]
fn the_extremes_of_each_form_are_shown() {
    for (form, stored, shown) in [
        (Form::Int, json!(i64::MIN), "-9223372036854775808"),
        (Form::Int, json!(u64::MAX), "18446744073709551615"),
        (Form::FxRaw, json!(i32::MIN), "-32768"),
        (Form::FxRaw, json!(i32::MAX), "32767.99998"),
        (Form::FxText, json!("-32767.99999"), "-32767.99999"),
        (Form::Float, json!(9007199254740991i64), "9007199254740991"),
    ] {
        assert_eq!(units(form, 1).show(&stored).unwrap(), shown);
    }
}
