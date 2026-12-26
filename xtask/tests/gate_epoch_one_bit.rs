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
fn gate_epoch_includes_the_one_bit_float_scan() {
    const PD_2_MERGE_SHA: &str = "7c12bb81865ed387a74dd39e0dbe4d03d5ba4036";
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("workspace root");
    assert!(
        GATE_EPOCH == PD_2_MERGE_SHA || git_is_ancestor(root, PD_2_MERGE_SHA, GATE_EPOCH),
        "PD-2 ({PD_2_MERGE_SHA}) must be an ancestor of GATE_EPOCH ({GATE_EPOCH})"
    );
}
