//! Numbers at the limits of the arithmetic (contract rules 3 and 4): whatever a tool file or config holds is read or
//! refused, and never overflows.

use serde_json::{Value, json};
use tools::{Dec, Form, NumberError, Steps, Tool, Units};

const FORMS: [Form; 4] = [Form::Int, Form::FxRaw, Form::FxText, Form::Float];
const SCALES: [u32; 3] = [1, 60, 1_000_000];

fn dec(text: &str) -> Dec {
    Dec::new(text).unwrap()
}

fn steps(form: Form, scale: u32, [min, max, step]: [&str; 3]) -> Result<Steps, NumberError> {
    let units = Units::new(form, scale).unwrap();
    Steps::new(units, &dec(min), &dec(max), &dec(step)).map_err(|(_, why)| why)
}

#[test]
fn a_range_too_wide_for_its_step_has_too_many_steps() {
    let (int, float) = ("100000000000000000000", "9000000000000000000000");
    for (form, bound, step) in [
        (Form::Int, int, "0.000000000000000001"),
        (Form::Float, float, "0.0000000000000001"),
    ] {
        let units = Units::new(form, 1_000_000).unwrap();
        let min = dec(&format!("-{bound}"));
        let refused = Steps::new(units, &min, &dec(bound), &dec(step));
        assert_eq!(refused, Err(("step", NumberError::TooManySteps)), "{form}");
    }
}

#[test]
fn a_tool_file_with_such_a_range_names_the_step() {
    let bound = "100000000000000000000";
    let tool = json!({"title": "T", "game": "g", "blocks": [{
        "slider": "/a", "as": "int", "scale": 1_000_000,
        "min": format!("-{bound}"), "max": bound, "step": "0.000000000000000001"
    }]});
    let error = Tool::parse(&tool.to_string()).unwrap_err();
    assert_eq!((error.block, error.field.as_str()), (Some(0), "step"));
}

/// Decimals around every limit in the crate: the forms' ranges at each scale, and the most digits and decimals.
fn decimals() -> Vec<String> {
    let mut all = vec!["0".to_string(), "0.000000000000000001".into()];
    let whole = [
        "1",
        "32767",
        "32768",
        "2147483647",
        "9007199254740991",
        "9223372036854775808",
        "18446744073709551615",
        "100000000000000000000",
    ];
    for whole in whole {
        for zeros in [0, 6, 17] {
            let whole = format!("{whole}{}", "0".repeat(zeros));
            if whole.len() <= 36 {
                let places = (36 - whole.len()).min(18);
                all.push(format!("{whole}.{}", "9".repeat(places.max(1))));
                all.push(whole);
            }
        }
    }
    all.push("9".repeat(36));
    all.retain(|text| Dec::new(text).is_ok());
    let negative: Vec<String> = all.iter().map(|text| format!("-{text}")).collect();
    all.extend(negative);
    all
}

#[test]
fn extreme_sliders_are_refused_or_work() {
    let all = decimals();
    let mut accepted = 0;
    for form in FORMS {
        for scale in SCALES {
            for (i, min) in all.iter().enumerate() {
                // Every pair of bounds, with a step that rotates through the list.
                for (j, max) in all.iter().enumerate() {
                    let step = &all[(i * 7 + j) % all.len()];
                    let Ok(steps) = steps(form, scale, [min, max, step]) else {
                        continue;
                    };
                    accepted += 1;
                    for k in [0, steps.last()] {
                        let stored = steps.value(k);
                        assert_eq!(steps.step_of(&stored), Ok(Some(k)));
                        assert_eq!(steps.show(&stored), Ok(steps.text(k)));
                    }
                }
            }
        }
    }
    assert!(accepted > 100, "{accepted} accepted");
}

#[test]
fn extreme_values_are_shown_or_refused() {
    let values: Vec<Value> = vec![
        json!(i64::MIN),
        json!(i64::MAX),
        json!(u64::MAX),
        json!(i32::MIN),
        json!(i32::MAX),
        json!(f64::MAX),
        json!(f64::MIN),
        json!(f64::MIN_POSITIVE),
        json!(5e-324),
        json!(-0.0),
        json!("32767.999999999999999999"),
        json!("-32767.999999999999999999"),
        json!(format!("{}1.5", "0".repeat(60))),
        json!("9".repeat(60)),
    ];
    for form in FORMS {
        for scale in SCALES {
            let units = Units::new(form, scale).unwrap();
            let slider = steps(form, scale, ["-1000", "1000", "500"]);
            let shown = values.iter().filter(|value| {
                if let Ok(slider) = &slider {
                    assert_eq!(slider.show(value).is_ok(), units.show(value).is_ok());
                }
                units.show(value).is_ok()
            });
            assert!(shown.count() >= 2, "{form} at {scale}");
            for text in decimals() {
                if let Ok(stored) = units.store(&dec(&text)) {
                    units.show(&stored).unwrap();
                }
            }
        }
    }
}
