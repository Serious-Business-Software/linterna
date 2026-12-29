use std::path::Path;
use std::process::Command;
use xtask::gate::remote::GATE_EPOCH;

fn git_is_ancestor(root: &Path, ancestor: &str, descendant: &str) -> bool {
    let mut cmd = Command::new("git");
    for (k, _) in std::env::vars_os() {
        if k.to_string_lossy().starts_with("GIT_") {
            cmd.env_remove(&k);
        }
    }
    cmd.env("GIT_NO_REPLACE_OBJECTS", "1")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null");
    cmd.arg("-C")
        .arg(root)
        .args(["merge-base", "--is-ancestor", ancestor, descendant])
        .output()
        .is_ok_and(|o| o.status.success())
}

#[test]
fn gate_epoch_includes_the_float_scan_of_field3d() {
    const SD_1_MERGE_SHA: &str = "6154d9e6f90e2e7f4544774b17ecf57a06cd01f6";
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("workspace root");
    assert!(
        GATE_EPOCH == SD_1_MERGE_SHA || git_is_ancestor(root, SD_1_MERGE_SHA, GATE_EPOCH),
        "SD-1 ({SD_1_MERGE_SHA}) must be an ancestor of GATE_EPOCH ({GATE_EPOCH})"
    );
}
