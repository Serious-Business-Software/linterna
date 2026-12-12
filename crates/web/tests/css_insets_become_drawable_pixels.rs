//! E5 rule 9 for the web player, built natively: `css_insets` turns the page's `env(safe-area-inset-*)` values into
//! drawable pixels (times the device pixel ratio, rounded up; negative and non-finite values as 0), and `is_phone`
//! needs a coarse pointer and a short side under 600 CSS pixels.

use web::screen::{css_insets, is_phone};

#[test]
fn css_insets_scale_and_round_up() {
    // An iPhone in portrait at 3x: 59 CSS pixels at the top, 34 at the bottom.
    assert_eq!(css_insets(0.0, 59.0, 0.0, 34.0, 3.0), [0, 177, 0, 102]);
    assert_eq!(
        css_insets(0.4, 0.34, 1.0, 2.5, 2.0),
        [1, 1, 2, 5],
        "rounded up"
    );
    assert_eq!(
        css_insets(10.0, 20.0, 30.0, 40.0, 1.0),
        [10, 20, 30, 40],
        "left, top, right, bottom"
    );
}

#[test]
fn bad_values_count_as_zero() {
    assert_eq!(
        css_insets(-5.0, f64::NAN, f64::INFINITY, 12.0, 2.0),
        [0, 0, 0, 24]
    );
    assert_eq!(css_insets(10.0, 10.0, 10.0, 10.0, f64::NAN), [0; 4]);
    assert_eq!(css_insets(10.0, 10.0, 10.0, 10.0, -1.0), [0; 4]);
    assert_eq!(css_insets(10.0, 10.0, 10.0, 10.0, 0.0), [0; 4]);
}

#[test]
fn phones_have_coarse_pointers_and_short_screens() {
    assert!(is_phone(true, 393.0));
    assert!(is_phone(true, 599.9));
    assert!(!is_phone(true, 600.0), "a small tablet");
    assert!(!is_phone(false, 393.0), "a narrow desktop window");
    assert!(!is_phone(true, f64::NAN));
}
