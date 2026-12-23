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
fn gate_epoch_includes_d3_float_free_registration() {
    const D3_G_MERGE_SHA: &str = "81208f9acb7a1fa977fc650c8a6ba7ec85e8a685";
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("workspace root");
    assert!(
        GATE_EPOCH == D3_G_MERGE_SHA || git_is_ancestor(root, D3_G_MERGE_SHA, GATE_EPOCH),
        "D3-G ({D3_G_MERGE_SHA}) must be an ancestor of GATE_EPOCH ({GATE_EPOCH})"
    );
}
