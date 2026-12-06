mod support;
use std::ffi::OsString;
use std::path::PathBuf;
use std::process::Command;
use support::TempRepo;
use xtask::gate::checks::clean;
use xtask::gate::disk::{parse_df_kib, prune_gate_worktrees_from};
use xtask::gate::env::{check_environment, scrub_from};
use xtask::gate::git::worktree;
use xtask::{Report, Status};

fn canon(repo: &TempRepo, name: &str) -> PathBuf {
    repo.path
        .canonicalize()
        .unwrap()
        .join(".worktrees")
        .join(name)
}

fn add(repo: &TempRepo, name: &str, extra: &[&str]) -> PathBuf {
    let p = repo.path.join(".worktrees").join(name);
    let mut args = vec!["worktree", "add", "-q"];
    args.extend(extra);
    args.push(p.to_str().unwrap());
    repo.git(&args);
    canon(repo, name)
}

fn started() -> (TempRepo, String) {
    let repo = TempRepo::new();
    let sha = repo.commit(&[("a.txt", "a\n")]);
    (repo, sha)
}

#[test]
fn a_cached_worktree_is_reused_only_while_it_is_a_clean_checkout_of_the_commit() {
    let (repo, sha) = started();
    let path = worktree(&repo.path, &sha).unwrap();
    assert_eq!(worktree(&repo.path, &sha).unwrap(), path);
    std::fs::write(path.join("a.txt"), "tampered\n").unwrap();
    let err = format!("{:#}", worktree(&repo.path, &sha).unwrap_err());
    assert!(
        err.contains("not a clean checkout") && err.contains("git worktree remove"),
        "{err}"
    );
    assert!(
        path.exists(),
        "a failed verification must never delete the worktree"
    );
    Command::new("git")
        .current_dir(&path)
        .args(["checkout", "--", "a.txt"])
        .output()
        .unwrap();
    std::fs::write(path.join("planted.rs"), "fn main() {}\n").unwrap();
    assert!(
        worktree(&repo.path, &sha).is_err(),
        "an untracked file must fail"
    );
    std::fs::remove_file(path.join("planted.rs")).unwrap();
    assert!(worktree(&repo.path, &sha).is_ok());
}

#[test]
fn a_cached_worktree_on_the_wrong_commit_or_a_branch_fails() {
    let (repo, sha) = started();
    let path = worktree(&repo.path, &sha).unwrap();
    let other = repo.commit(&[("b.txt", "b\n")]);
    Command::new("git")
        .current_dir(&path)
        .args(["checkout", "-q", "--detach", &other])
        .output()
        .unwrap();
    assert!(worktree(&repo.path, &sha).is_err(), "wrong commit");
    let plain = repo
        .path
        .join(".worktrees")
        .join(format!("gate-{}", &other[..12]));
    std::fs::create_dir_all(&plain).unwrap();
    assert!(
        worktree(&repo.path, &other).is_err(),
        "an unregistered directory"
    );
}

#[test]
fn pruning_never_removes_dirty_kept_cwd_branch_or_locked_worktrees() {
    let (repo, _) = started();
    let dirty = add(&repo, "gate-aaaaaaaaaaaa", &["--detach"]);
    std::fs::write(dirty.join("edit.txt"), "work in progress\n").unwrap();
    let cwd = add(&repo, "gate-bbbbbbbbbbbb", &["--detach"]);
    let branch = add(&repo, "gate-cccccccccccc", &["-b", "gate-branch"]);
    let locked = add(&repo, "gate-dddddddddddd", &["--detach"]);
    repo.git(&["worktree", "lock", locked.to_str().unwrap()]);
    add(&repo, "gate-eeeeeeeeeeee", &["--detach"]);
    add(&repo, "gate-answer-ffffffffffff", &["--detach"]);
    let inside = cwd.join("sub");
    std::fs::create_dir_all(&inside).unwrap();
    let removed = prune_gate_worktrees_from(&repo.path, &[], &inside).unwrap();
    assert_eq!(
        removed, 2,
        "only the clean gate and gate-answer worktrees go"
    );
    for survivor in [&dirty, &cwd, &branch, &locked] {
        assert!(survivor.exists(), "{survivor:?} must survive");
    }
    assert!(!canon(&repo, "gate-eeeeeeeeeeee").exists());
    assert!(!canon(&repo, "gate-answer-ffffffffffff").exists());
    assert!(dirty.join("edit.txt").exists());
}

#[test]
fn zero_free_kib_is_a_low_reading_not_an_error() {
    let df = "Filesystem 1024-blocks Used Available Capacity Mounted on\n/dev/x 100 100 0 100% /\n";
    assert_eq!(parse_df_kib(df).unwrap(), 0);
    assert!(parse_df_kib("h\nfs 1 2 nope 4 /\n").is_err());
}

#[test]
fn an_ancestor_cargo_config_or_toolchain_override_fails_the_environment_check() {
    let (repo, _) = started();
    let home = repo.path.join("home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(repo.path.join(".worktrees")).unwrap();
    assert!(check_environment(&repo.path, &home, "HEAD").is_ok());
    for (file, text) in [
        (
            ".worktrees/.cargo/config.toml",
            "[build]\nrustc-wrapper = \"x\"\n",
        ),
        (".worktrees/.cargo/config", "[build]\n"),
        (
            ".worktrees/rust-toolchain.toml",
            "[toolchain]\nchannel = \"nightly\"\n",
        ),
    ] {
        let p = repo.path.join(file);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, text).unwrap();
        let err = format!(
            "{:#}",
            check_environment(&repo.path, &home, "HEAD").unwrap_err()
        );
        assert!(err.contains(file.rsplit('/').next().unwrap()), "{err}");
        std::fs::remove_file(p).unwrap();
    }
    assert!(check_environment(&repo.path, &home, "HEAD").is_ok());
}

#[test]
fn the_main_checkouts_own_tracked_cargo_config_is_allowed_until_it_is_edited() {
    let repo = TempRepo::new();
    repo.commit(&[(
        ".cargo/config.toml",
        "[alias]\nxtask = \"run -p xtask --\"\n",
    )]);
    std::fs::create_dir_all(repo.path.join(".worktrees")).unwrap();
    let home = repo.path.join("home");
    let note = check_environment(&repo.path, &home, "HEAD").unwrap();
    assert!(note.contains("unreadable"), "{note}");
    let parent = repo.git(&["rev-parse", "HEAD"]);
    // Tracked and unmodified, but different from the parent's blob: refused.
    repo.commit(&[(".cargo/config.toml", "[build]\njobs = 2\n")]);
    assert!(check_environment(&repo.path, &home, &parent).is_err());
    assert!(check_environment(&repo.path, &home, "HEAD").is_ok());
    std::fs::write(
        repo.path.join(".cargo/config.toml"),
        "[build]\nrustc-wrapper = \"x\"\n",
    )
    .unwrap();
    assert!(check_environment(&repo.path, &home, "HEAD").is_err());
}

#[test]
fn scrub_removes_compiler_and_cargo_overrides_but_keeps_the_rest() {
    let names = [
        "RUSTFLAGS",
        "RUSTC_WRAPPER",
        "RUSTC_WORKSPACE_WRAPPER",
        "RUSTDOCFLAGS",
        "CARGO_ENCODED_RUSTFLAGS",
        "CARGO_BUILD_RUSTFLAGS",
        "CARGO_TARGET_AARCH64_APPLE_DARWIN_RUNNER",
        "RUSTC",
        "RUSTDOC",
        "RUSTUP_TOOLCHAIN",
        "RUSTC_BOOTSTRAP",
        "PROPTEST_CASES",
        "CARGO_NET_OFFLINE",
        "CARGO_REGISTRIES_X_TOKEN",
        "__CARGO_TEST_CHANNEL_OVERRIDE_DO_NOT_USE_THIS",
        "PATH",
        "HOME",
        "CARGO_HOME",
    ];
    let mut cmd = Command::new("cargo");
    scrub_from(&mut cmd, names.iter().map(OsString::from));
    let removed: Vec<String> = cmd
        .get_envs()
        .filter(|(_, v)| v.is_none())
        .map(|(k, _)| k.to_string_lossy().into_owned())
        .collect();
    assert_eq!(removed.len(), 15, "{removed:?}");
    assert!(
        !removed
            .iter()
            .any(|k| k == "PATH" || k == "HOME" || k == "CARGO_HOME")
    );
}

#[test]
fn the_clean_check_looks_at_the_tree_when_the_candidate_is_the_resolved_head() {
    let (repo, sha) = started();
    std::fs::write(repo.path.join("a.txt"), "dirty\n").unwrap();
    for candidate in ["HEAD", sha.as_str()] {
        let mut report = Report::default();
        clean::check(&mut report, &repo.path, candidate);
        assert_eq!(report.rows[0].1, Status::Fail, "{candidate}");
    }
}
