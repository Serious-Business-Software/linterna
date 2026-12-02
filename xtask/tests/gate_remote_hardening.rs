mod support;

use std::os::unix::fs::PermissionsExt;
use support::TempRepo;
use xtask::gate::git::{git, trees};
use xtask::gate::remote::{TRUSTED_URL, effective_url, judge, write_private};

#[test]
fn gate_git_ignores_replace_objects() {
    let repo = TempRepo::new();
    let a = repo.commit(&[("a.txt", "a\n")]);
    let b = repo.commit(&[("a.txt", "b\n")]);
    let real = repo.git(&["rev-parse", &format!("{a}^{{tree}}")]);
    repo.git(&["replace", &a, &b]);
    let seen = git(&repo.path, &["rev-parse", &format!("{a}^{{tree}}")]).unwrap();
    assert_eq!(seen.trim(), real);
    assert_eq!(trees(&repo.path, &[a.as_str()]).unwrap(), vec![real]);
}

#[test]
fn the_trusted_url_is_not_rewritten() {
    assert_eq!(effective_url(), Ok(TRUSTED_URL.to_string()));
}

#[test]
fn a_shallow_or_grafted_repository_fails_closed() {
    let repo = TempRepo::new();
    let base = repo.commit(&[("a.txt", "a\n")]);
    let parent = repo.commit(&[("b.txt", "b\n")]);
    let candidate = repo.commit(&[("c.txt", "c\n")]);
    std::fs::write(repo.path.join(".git/info/grafts"), format!("{parent}\n")).unwrap();
    let e = judge(&repo.path, &parent, &candidate, &base, &base).unwrap_err();
    assert!(e.contains("shallow or grafted"), "{e}");
    std::fs::remove_file(repo.path.join(".git/info/grafts")).unwrap();
    let url = format!("file://{}", repo.path.display());
    let shallow = repo.path.join("shallow");
    let out = std::process::Command::new("git")
        .args(["clone", "-q", "--depth", "2", &url])
        .arg(&shallow)
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let e = judge(&shallow, &parent, &candidate, &parent, &parent).unwrap_err();
    assert!(e.contains("shallow or grafted"), "{e}");
}

#[test]
fn the_judge_app_is_written_privately_and_verified() {
    let (dir, file) = write_private(b"# app\n").unwrap();
    let mode = std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o700);
    assert_eq!(std::fs::read(&file).unwrap(), b"# app\n");
    assert!(!dir.starts_with(env!("CARGO_MANIFEST_DIR")));
    let (other, _) = write_private(b"# app\n").unwrap();
    assert_ne!(dir, other);
    std::fs::remove_dir_all(dir).unwrap();
    std::fs::remove_dir_all(other).unwrap();
}
