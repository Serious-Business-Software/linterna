//! `cargo xtask docs snapshot`: checked pages of a tag are copied into the website repository.

mod support;
use std::path::{Path, PathBuf};
use support::TempRepo;
use xtask::docs::unique_temp;
use xtask::docs_snapshot::snapshot;

fn page(body: &str) -> String {
    format!(
        "---\ntitle: \"T\"\nweight: 1\ndescription: \"d\"\nengine_version: \"1.2.3\"\n---\n\n{body}"
    )
}

/// An engine repository at version 1.2.3 with one docs page that uses the version facts, tagged v1.2.3.
fn engine() -> TempRepo {
    let repo = TempRepo::new();
    repo.commit(&[
        (
            "Cargo.toml",
            "[workspace]\nmembers = []\n\n[workspace.package]\nversion = \"1.2.3\"\n",
        ),
        ("rust-toolchain.toml", "[toolchain]\nchannel = \"1.95.0\"\n"),
    ]);
    repo.git(&["tag", "v1.2.3"]);
    repo.commit(&[
        ("docs/site/_index.md", &page("Hello.\n")),
        ("docs/site/start/_index.md", &page("Start.\n")),
        (
            "docs/site/start/install.md",
            &page("Needs Rust %%RUST_VERSION%% for %%TAG%% (%%ENGINE_VERSION%%).\n"),
        ),
    ]);
    repo
}

/// A site repository: a Hugo config and an older docs version list.
struct Site(PathBuf);

impl Site {
    fn new(versions: &str) -> Site {
        let dir = unique_temp("docs-site");
        std::fs::create_dir_all(dir.join("data")).unwrap();
        std::fs::write(dir.join("hugo.toml"), "baseURL = \"/\"\n").unwrap();
        std::fs::write(dir.join("data/docs_versions.json"), versions).unwrap();
        Site(dir)
    }
    fn read(&self, rel: &str) -> String {
        std::fs::read_to_string(self.0.join(rel)).unwrap()
    }
}

impl Drop for Site {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn passes(_: &Path, _: &Path) -> anyhow::Result<bool> {
    Ok(true)
}

#[test]
fn writes_pages_with_version_facts_and_the_version_list() {
    let repo = engine();
    let site = Site::new("{\"latest\": \"v1.0.0\", \"versions\": [\"v1.0.0\"]}");
    snapshot(&repo.path, "v1.2.3", &site.0, &passes).unwrap();
    let text = site.read("content/en/docs/v1.2.3/start/install.md");
    assert!(
        text.contains("Needs Rust 1.95.0 for v1.2.3 (1.2.3)."),
        "{text}"
    );
    assert!(site.0.join("content/en/docs/v1.2.3/_index.md").exists());
    let list: serde_json::Value =
        serde_json::from_str(&site.read("data/docs_versions.json")).unwrap();
    assert_eq!(list["latest"], "v1.2.3");
    assert_eq!(list["versions"], serde_json::json!(["v1.2.3", "v1.0.0"]));
}

#[test]
fn an_older_tag_keeps_latest_and_replaces_stale_pages() {
    let repo = engine();
    let site = Site::new("{\"latest\": \"v2.0.0\", \"versions\": [\"v2.0.0\"]}");
    std::fs::create_dir_all(site.0.join("content/en/docs/v1.2.3")).unwrap();
    std::fs::write(site.0.join("content/en/docs/v1.2.3/stale.md"), "old").unwrap();
    snapshot(&repo.path, "v1.2.3", &site.0, &passes).unwrap();
    assert!(!site.0.join("content/en/docs/v1.2.3/stale.md").exists());
    let list: serde_json::Value =
        serde_json::from_str(&site.read("data/docs_versions.json")).unwrap();
    assert_eq!(list["latest"], "v2.0.0");
    assert_eq!(list["versions"], serde_json::json!(["v2.0.0", "v1.2.3"]));
}

#[test]
fn refuses_uncommitted_pages() {
    let repo = engine();
    std::fs::write(
        repo.path.join("docs/site/start/install.md"),
        page("Edited.\n"),
    )
    .unwrap();
    let site = Site::new("{\"latest\": \"v1.0.0\", \"versions\": [\"v1.0.0\"]}");
    let err = snapshot(&repo.path, "v1.2.3", &site.0, &passes)
        .unwrap_err()
        .to_string();
    assert!(err.contains("uncommitted"), "{err}");
    assert!(!site.0.join("content").exists());
}

#[test]
fn refuses_a_tag_that_is_not_the_workspace_version() {
    let repo = engine();
    repo.git(&["tag", "v9.9.9", "v1.2.3"]);
    let site = Site::new("{\"latest\": \"v1.0.0\", \"versions\": [\"v1.0.0\"]}");
    let err = snapshot(&repo.path, "v9.9.9", &site.0, &passes)
        .unwrap_err()
        .to_string();
    assert!(err.contains("9.9.9") && err.contains("1.2.3"), "{err}");
    let err = snapshot(&repo.path, "v8.0.0", &site.0, &passes)
        .unwrap_err()
        .to_string();
    assert!(err.contains("v8.0.0"), "{err}");
}

#[test]
fn refuses_when_the_check_fails() {
    let repo = engine();
    let site = Site::new("{\"latest\": \"v1.0.0\", \"versions\": [\"v1.0.0\"]}");
    let err = snapshot(&repo.path, "v1.2.3", &site.0, &|_, _| Ok(false))
        .unwrap_err()
        .to_string();
    assert!(err.contains("check"), "{err}");
    assert!(!site.0.join("content").exists());
}

#[test]
fn check_rejects_an_unknown_version_fact() {
    let dir = unique_temp("docs-fact");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("_index.md"),
        page("Uses %%RUST_VERSON%% and %%TAG%%.\n"),
    )
    .unwrap();
    let found = xtask::docs::check_site(&dir, "1.2.3");
    assert!(
        found.iter().any(|f| f.contains("%%RUST_VERSON%%")),
        "{found:?}"
    );
    assert!(!found.iter().any(|f| f.contains("%%TAG%%")), "{found:?}");
    std::fs::remove_dir_all(&dir).unwrap();
}
