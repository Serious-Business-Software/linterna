//! The generated activity listens to the motion sensors only while the game wants them and is in front, says how the
//! screen is turned with every sample, and asks for no permission.

use devtools::android_gradle::AndroidProject;
use std::path::Path;

fn project() -> AndroidProject {
    AndroidProject::new(
        "tilt",
        "dev.example.tilt",
        Path::new("/work/tilt"),
        Path::new("/work/linterna"),
        false,
    )
}

/// The text of a function in the activity, up to the next blank line.
fn function(activity: &str, start: &str) -> String {
    let from = activity
        .find(start)
        .unwrap_or_else(|| panic!("no {start:?} in the activity"));
    let rest = &activity[from..];
    rest[..rest.find("\n\n").unwrap_or(rest.len())].to_string()
}

#[test]
fn the_sensors_run_only_while_wanted_and_in_front() {
    let activity = project().main_activity_kt();
    assert!(activity.contains("@Keep\n    fun setMotion(on: Boolean)"));
    let listen = function(&activity, "private fun listenToMotion()");
    let stop = listen.find("unregisterListener(motionListener)").unwrap();
    let check = listen
        .find("if (!motionWanted || !inFront) return")
        .unwrap();
    let start = listen.find("registerListener(motionListener, ").unwrap();
    assert!(stop < check && check < start, "{listen}");
    assert!(function(&activity, "override fun onPause()").contains("inFront = false"));
    assert!(function(&activity, "override fun onResume()").contains("inFront = true"));
}

#[test]
fn every_sample_says_how_the_screen_is_turned() {
    let activity = project().main_activity_kt();
    let changed = function(
        &activity,
        "override fun onSensorChanged(event: SensorEvent)",
    );
    assert!(
        changed.contains("if (nativeReady) nativeMotion(") && changed.contains("screenRotation()"),
        "{changed}"
    );
    assert!(changed.contains("event.timestamp"), "{changed}");
}

#[test]
fn a_phone_without_a_gravity_sensor_falls_back_to_the_accelerometer() {
    let activity = project().main_activity_kt();
    let listen = function(&activity, "private fun listenToMotion()");
    for sensor in [
        "TYPE_GRAVITY",
        "TYPE_LINEAR_ACCELERATION",
        "TYPE_ACCELEROMETER",
        "TYPE_GYROSCOPE",
    ] {
        assert!(listen.contains(sensor), "{sensor} missing from {listen}");
    }
}

#[test]
fn it_asks_for_no_permission_and_needs_no_sensor() {
    let manifest = project().android_manifest();
    assert_eq!(manifest.matches("<uses-permission").count(), 1, "vibration");
    assert!(!manifest.contains("android.hardware.sensor"));
}
