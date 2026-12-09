//! The host environment's defaults (Clarifications, host types): `UiEnv::headless` is 100% text, normal contrast,
//! English, motion on, the default controls and no safe-area insets, and later fields are set with `..`.

use game::buttons;
use ui::{Contrast, Insets, TextScale, UiControls, UiEnv, UiWarning};

#[test]
fn headless_is_the_plain_desktop_environment() {
    let env = UiEnv::headless();
    assert_eq!(env.text_scale, TextScale::P100);
    assert_eq!(env.contrast, Contrast::Normal);
    assert_eq!(env.locale.to_string(), "en");
    assert!(!env.reduce_motion);
    assert_eq!(env.safe_area, Insets::default());
    assert_eq!(
        env.controls,
        UiControls {
            confirm: buttons::ACTION | buttons::START,
            back: buttons::BACK,
            next_tab: 0,
            prev_tab: 0,
        }
    );
    assert_eq!(env, UiEnv::headless());
}

#[test]
fn text_scales_are_whole_percentages() {
    let all = [
        TextScale::P100,
        TextScale::P125,
        TextScale::P150,
        TextScale::P200,
    ];
    assert_eq!(all.map(TextScale::percent), [100, 125, 150, 200]);
    assert_eq!(TextScale::default(), TextScale::P100);
}

#[test]
fn environments_change_by_struct_update() {
    let phone = UiEnv {
        text_scale: TextScale::P150,
        contrast: Contrast::High,
        safe_area: Insets {
            top: 0,
            right: 59,
            bottom: 21,
            left: 59,
        },
        ..UiEnv::headless()
    };
    assert_ne!(phone, UiEnv::headless());
    assert_eq!(phone.controls, UiControls::default());
    let warning = UiWarning::FontSize {
        wanted: 30,
        used: 24,
    };
    assert_eq!(warning.clone(), warning);
}
