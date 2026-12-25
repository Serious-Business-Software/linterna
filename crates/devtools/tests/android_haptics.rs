//! The generated activity plays a predefined effect from API 29, and a timed vibration on an older phone and where the
//! phone says it has no such effect (PH-11).

use devtools::android_gradle::AndroidProject;
use std::path::Path;

/// The activity's `haptic` function.
fn haptic() -> String {
    let project = AndroidProject::new(
        "tap",
        "dev.example.tap",
        Path::new("/work/tap"),
        Path::new("/work/linterna"),
        false,
    );
    let activity = project.main_activity_kt();
    let from = activity
        .find("@Keep\n    fun haptic(effect: Int, amplitude: Int, durationMs: Int)")
        .expect("the activity has `haptic`, kept for the Rust side");
    let rest = &activity[from..];
    rest[..rest.find("\n\n").unwrap_or(rest.len())].to_string()
}

#[test]
fn a_predefined_effect_needs_api_29() {
    let haptic = haptic();
    let old = haptic
        .find("Build.VERSION.SDK_INT < Build.VERSION_CODES.Q")
        .unwrap();
    let effect = haptic
        .find("VibrationEffect.createPredefined(effect)")
        .unwrap();
    assert!(old < effect, "{haptic}");
}

#[test]
fn a_phone_without_the_effect_gets_a_timed_vibration() {
    let haptic = haptic();
    let api = haptic
        .find("Build.VERSION.SDK_INT >= Build.VERSION_CODES.R")
        .unwrap();
    let asked = haptic.find("areAllEffectsSupported(effect)").unwrap();
    assert!(api < asked, "asking needs API 30: {haptic}");
    assert!(
        haptic.contains("Vibrator.VIBRATION_EFFECT_SUPPORT_NO"),
        "{haptic}"
    );
    assert!(
        haptic.contains("vibrate(amplitude, durationMs)"),
        "{haptic}"
    );
}
