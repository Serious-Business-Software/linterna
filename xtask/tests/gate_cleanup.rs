mod support;
use std::path::Path;
use support::TempRepo;
use xtask::gate::disk::{
    MIN_FREE_KIB, free_kib, gate_worktrees, parse_df_free_kib, prune_gate_worktrees,
};

const DF: &str = "Filesystem     1024-blocks      Used Available Capacity  Mounted on\n/dev/disk3s1s1   971350180  13631488  36700160    27%    /\n";

fn add(repo: &TempRepo, name: &str) {
    let p = repo.path.join(".worktrees").join(name);
    repo.git(&["worktree", "add", "-q", "--detach", p.to_str().unwrap()]);
}

fn repo_with_worktrees(names: &[&str]) -> TempRepo {
    let repo = TempRepo::new();
    repo.commit(&[("a.txt", "a\n")]);
    for n in names {
        add(&repo, n);
    }
    repo
}

fn canon(repo: &TempRepo, name: &str) -> std::path::PathBuf {
    repo.path
        .canonicalize()
        .unwrap()
        .join(".worktrees")
        .join(name)
}

#[test]
fn prune_removes_only_unkept_gate_worktrees() {
    let repo = repo_with_worktrees(&[
        "gate-aaaaaaaaaaaa",
        "gate-bbbbbbbbbbbb",
        "gate-cccccccccccc",
        "keepme",
    ]);
    let plain = repo.path.join(".worktrees/gate-dddddddddddd");
    std::fs::create_dir_all(&plain).unwrap();
    let keep = canon(&repo, "gate-bbbbbbbbbbbb");
    assert_eq!(prune_gate_worktrees(&repo.path, &[keep]).unwrap(), 2);
    let wt = repo.path.join(".worktrees");
    assert!(!wt.join("gate-aaaaaaaaaaaa").exists());
    assert!(!wt.join("gate-cccccccccccc").exists());
    assert!(wt.join("gate-bbbbbbbbbbbb").exists());
    assert!(wt.join("keepme").exists());
    assert!(plain.exists());
    let listed = repo.git(&["worktree", "list"]);
    assert!(
        listed.contains("keepme") && listed.contains("gate-bbbbbbbbbbbb"),
        "{listed}"
    );
    assert!(!listed.contains("gate-aaaa"), "{listed}");
}

#[test]
fn gate_worktrees_matches_names_exactly() {
    let repo = repo_with_worktrees(&[
        "gate-short",
        "gate-AAAAAAAAAAAA",
        "gate-aaaaaaaaaaaaa",
        "gate-0123456789ab",
        "other",
    ]);
    assert_eq!(
        gate_worktrees(&repo.path).unwrap(),
        vec![canon(&repo, "gate-0123456789ab")]
    );
}

#[test]
fn parse_df_reads_the_available_column_in_kib() {
    assert_eq!(parse_df_free_kib(DF).unwrap(), 36_700_160);
    for bad in [
        "",
        "garbage",
        "header only\n",
        "h\nfs 1 2 notanumber 4 /\n",
        "h\nfs 1 2 0 4 /\n",
    ] {
        assert!(parse_df_free_kib(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn free_kib_of_root_is_positive_and_threshold_is_ten_gib() {
    assert!(free_kib(Path::new("/")).unwrap() > 0);
    assert_eq!(MIN_FREE_KIB, 10 * 1024 * 1024);
}
