use std::path::Path;
use std::process::Command;
use xtask::gate::remote::GATE_EPOCH;

fn git_clean(root: &Path, args: &[&str]) -> std::process::Output {
    let mut cmd = Command::new("git");
    for (k, _) in std::env::vars_os() {
        if k.to_string_lossy().starts_with("GIT_") {
            cmd.env_remove(&k);
        }
    }
    cmd.arg("-C").arg(root).args(args).output().unwrap()
}

#[test]
fn gate_epoch_is_a_lowercase_hex_ancestor_of_head() {
    assert_eq!(GATE_EPOCH.len(), 40, "GATE_EPOCH must be a 40-char SHA");
    assert!(
        GATE_EPOCH
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
        "GATE_EPOCH must be lowercase hex, got {GATE_EPOCH:?}"
    );
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask crate sits directly under the repository root");
    let commit = format!("{GATE_EPOCH}^{{commit}}");
    let verify = git_clean(root, &["rev-parse", "--verify", "--quiet", &commit]);
    assert!(
        verify.status.success(),
        "GATE_EPOCH {GATE_EPOCH} must exist as a commit in this repository: {}",
        String::from_utf8_lossy(&verify.stderr)
    );
    let ancestor = git_clean(root, &["merge-base", "--is-ancestor", GATE_EPOCH, "HEAD"]);
    assert!(
        ancestor.status.success(),
        "GATE_EPOCH {GATE_EPOCH} must be an ancestor of HEAD: {}",
        String::from_utf8_lossy(&ancestor.stderr)
    );
}
