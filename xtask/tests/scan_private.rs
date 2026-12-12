//! `scan-private` (games split plan, section 7) on a throwaway repository: a planted literal is found in an old
//! commit's blob that the tip no longer has, in a commit message and in an author's email; a binary blob is checked
//! for literals but not for shapes; ordinary text such as `pos.local`, `disk-cache` and `git@github.com` is clean.

use devtools::scan_private::{Finding, scan};
use std::path::{Path, PathBuf};
use std::process::Command;

const PLANTED: &str = "Quokka-Lantern-7731";

fn git(repo: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args([
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=1+fixture@users.noreply.github.com",
        ])
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn commit(repo: &Path, files: &[(&str, &[u8])], message: &str, author: Option<&str>) -> String {
    for (path, bytes) in files {
        std::fs::write(repo.join(path), bytes).unwrap();
    }
    git(repo, &["add", "-A"]);
    let mut args = vec!["commit", "-q", "--allow-empty", "-m", message];
    if let Some(author) = author {
        args.extend(["--author", author]);
    }
    git(repo, &args);
    git(repo, &["rev-parse", "--short", "HEAD"])
}

fn repo(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("xtask-scan-private-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    git(&dir, &["init", "-q", "-b", "develop"]);
    dir
}

fn scan_for(repo: &Path) -> Vec<Finding> {
    scan(repo, &[PLANTED.to_ascii_lowercase()], &[]).unwrap()
}

#[test]
fn a_literal_in_an_old_blob_is_found_with_its_commit_path_and_line() {
    let root = repo("blob");
    let old = commit(
        &root,
        &[("notes.txt", format!("one\nsee {PLANTED} here\n").as_bytes())],
        "add notes",
        None,
    );
    std::fs::remove_file(root.join("notes.txt")).unwrap();
    commit(&root, &[("readme.txt", b"clean\n")], "drop notes", None);
    let found = scan_for(&root);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].place, "notes.txt:2");
    assert_eq!(found[0].commit, old);
    assert_eq!(found[0].rule, "private pattern");
    assert!(
        found[0].masked.starts_with("qu") && !found[0].masked.contains("lantern"),
        "{found:?}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_literal_in_a_message_or_an_author_is_found() {
    let root = repo("identity");
    commit(
        &root,
        &[("a.txt", b"a\n")],
        &format!("tune the {PLANTED} lights"),
        None,
    );
    let author = format!(
        "Someone <{}@users.noreply.github.com>",
        PLANTED.to_ascii_lowercase()
    );
    commit(&root, &[("b.txt", b"b\n")], "plain", Some(&author));
    let places: Vec<String> = scan_for(&root).into_iter().map(|f| f.place).collect();
    assert_eq!(places, ["author", "message"], "newest commit first");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn binary_blobs_are_checked_for_literals_but_not_shapes() {
    let root = repo("binary");
    let mut planted = b"\x89PNG\0\0meta:".to_vec();
    planted.extend(PLANTED.as_bytes());
    let mut shaped = b"\x89PNG\0\0".to_vec();
    shaped.extend(b"/Users/someone/art/ person@example.com");
    commit(
        &root,
        &[("sprite.png", &planted), ("other.png", &shaped)],
        "art",
        None,
    );
    let found = scan_for(&root);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].place, "sprite.png");
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn shapes_in_text_are_found_and_ordinary_text_is_clean() {
    let root = repo("shapes");
    let key = format!("-----BEGIN {}PRIVATE KEY-----", "RSA ");
    let text = format!(
        "{key}\nlet p = pos.local;\ncache: disk-cache-0123456789abcdefghijkl\nurl = \"git@github.com:org/game.git\"\nicon@2x.png\nby 1+x@users.noreply.github.com\n"
    );
    commit(&root, &[("src.rs", text.as_bytes())], "text", None);
    let found = scan_for(&root);
    let rules: Vec<(&str, &str)> = found.iter().map(|f| (f.place.as_str(), f.rule)).collect();
    assert_eq!(rules, [("src.rs:1", "private key")], "{found:?}");
    let _ = std::fs::remove_dir_all(&root);
}
