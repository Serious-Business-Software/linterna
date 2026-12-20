use devtools::android_gradle::AndroidProject;
use std::path::Path;

#[test]
fn the_generated_manifest_turns_auto_backup_off() {
    let project = AndroidProject::new(
        "demo-game",
        "dev.example.demo",
        Path::new("/work/demo"),
        Path::new("/work/linterna"),
        false,
    );
    let manifest = project.android_manifest();
    assert!(
        manifest.contains("android:allowBackup=\"false\""),
        "{manifest}"
    );
    assert!(!manifest.contains("android:allowBackup=\"true\""));
}
