//! `cargo xtask docs snapshot` copies only plain Markdown pages, never a symlink or another kind of file.

mod support;
use std::path::Path;
use support::TempRepo;
use xtask::docs::unique_temp;
use xtask::docs_snapshot::snapshot;

fn page() -> String {
    "---\ntitle: \"T\"\nweight: 1\ndescription: \"d\"\nengine_version: \"1.2.3\"\n---\n\nHi.\n"
        .to_string()
}

fn passes(_: &Path, _: &Path) -> anyhow::Result<bool> {
    Ok(true)
}

fn refused(extra: &str, symlink: bool) -> String {
    let repo = TempRepo::new();
    repo.commit(&[
        ("Cargo.toml", "[workspace.package]\nversion = \"1.2.3\"\n"),
        ("rust-toolchain.toml", "[toolchain]\nchannel = \"1.95.0\"\n"),
    ]);
    repo.git(&["tag", "v1.2.3"]);
    repo.commit(&[("docs/site/_index.md", &page())]);
    if symlink {
        std::os::unix::fs::symlink("/etc/hosts", repo.path.join(extra)).unwrap();
    } else {
        std::fs::write(repo.path.join(extra), "x").unwrap();
    }
    repo.git(&["add", "-A"]);
    repo.git(&["commit", "-q", "-m", "more"]);
    let site = unique_temp("docs-files-site");
    std::fs::create_dir_all(&site).unwrap();
    std::fs::write(site.join("hugo.toml"), "x = 1\n").unwrap();
    let err = snapshot(&repo.path, "v1.2.3", &site, &passes)
        .unwrap_err()
        .to_string();
    assert!(!site.join("content").exists());
    std::fs::remove_dir_all(&site).unwrap();
    err
}

#[test]
fn refuses_a_symlink() {
    let err = refused("docs/site/secret.md", true);
    assert!(err.contains("symlink"), "{err}");
}

#[test]
fn refuses_a_file_that_is_not_a_page() {
    let err = refused("docs/site/data.bin", false);
    assert!(err.contains("not a .md page"), "{err}");
}
