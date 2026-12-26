//! Resize and fold contract: on Android a game keeps clear of the camera and of the title bar a window has in desktop or
//! freeform mode, and its activity lives through every change of the window.

use devtools::android_gradle::AndroidProject;
use std::path::Path;

fn project() -> AndroidProject {
    AndroidProject::new(
        "tap",
        "dev.example.tap",
        Path::new("/work/tap"),
        Path::new("/work/linterna"),
        false,
    )
}

#[test]
fn the_insets_are_the_cameras_and_the_title_bars() {
    let activity = project().main_activity_kt();
    let from = activity
        .find("ViewCompat.setOnApplyWindowInsetsListener(")
        .expect("the activity listens to insets");
    let listener = &activity[from..];
    let listener = &listener[..listener.find("ViewCompat.requestApplyInsets").unwrap()];
    assert!(
        listener.contains(
            "WindowInsetsCompat.Type.displayCutout() or WindowInsetsCompat.Type.captionBar()"
        ),
        "{listener}"
    );
    let order = "covered.top, covered.bottom, covered.left, covered.right";
    assert_eq!(listener.matches(order).count(), 2, "{listener}");
}
