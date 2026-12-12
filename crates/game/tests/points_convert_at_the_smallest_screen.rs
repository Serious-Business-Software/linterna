//! E5 rule 3: frame units that are at least a number of points on every supported screen.

use game::{Screen, ScreenAlign, ScreenFit};

#[test]
fn portrait_points_follow_the_320_by_568_minimum() {
    let s = Screen::PORTRAIT;
    assert_eq!(s.points(44), 100);
    assert_eq!(s.points(16), 37);
    assert_eq!(s.points(0), 0);
    assert_eq!(s.points(1), 3);
    assert_eq!(s.touch_target, s.points(44));
    assert_eq!(s.touch_target, 100);
    assert_eq!(s.points(u16::MAX), u16::MAX);
}

#[test]
fn presets_hold_their_documented_values() {
    let l = Screen::LANDSCAPE;
    assert_eq!(l.size, [1280, 720]);
    assert_eq!(l.fit, ScreenFit::Output);
    assert_eq!(l.align, ScreenAlign::Center);
    assert!(!l.bleed);
    assert_eq!(l.min_points, [568, 320]);
    assert_eq!(l.touch_target, 48);
    assert_eq!(l.points(44), 100);
    assert_eq!(Screen::default(), l);
    let p = Screen::PORTRAIT;
    assert_eq!(p.size, [720, 1280]);
    assert_eq!(p.fit, ScreenFit::Safe);
    assert_eq!(p.align, ScreenAlign::BottomOnPhones);
    assert!(p.bleed);
    assert_eq!(p.min_points, [320, 568]);
}

#[test]
fn builders_set_one_field_each() {
    let s = Screen::new(400, 600);
    assert_eq!(s.min_points, [320, 568]);
    assert_eq!(Screen::new(600, 600).min_points, [568, 320]);
    assert_eq!(s.min_points(0, 0).min_points, [1, 1]);
    assert_eq!(s.touch_target(64).touch_target, 64);
    assert_eq!(s.fit(ScreenFit::Safe).fit, ScreenFit::Safe);
    assert!(s.bleed(true).bleed);
    assert_eq!(s.align(ScreenAlign::BottomOnPhones).size, [400, 600]);
    // One point per unit when the minimum equals the size; rounding up otherwise.
    let one = Screen::new(300, 500).min_points(300, 500);
    assert_eq!(one.points(44), 44);
    assert_eq!(Screen::new(301, 500).min_points(300, 500).points(10), 11);
}

#[test]
fn fits_checks_both_sides_of_the_safe_area() {
    let s = Screen::PORTRAIT;
    assert!(s.fits([320, 568]));
    assert!(s.fits([393, 759]));
    assert!(!s.fits([319, 568]));
    assert!(!s.fits([320, 567]));
    assert!(!s.fits([0, 0]));
}

#[test]
#[should_panic(expected = "screen width must be 1 to 4096")]
fn a_zero_width_is_refused() {
    let _ = Screen::new(0, 10);
}

#[test]
#[should_panic(expected = "screen height must be 1 to 4096")]
fn a_huge_height_is_refused() {
    let _ = Screen::new(10, 4097);
}
