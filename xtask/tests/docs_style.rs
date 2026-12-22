//! `cargo xtask docs check`: the style rules and the group index.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

static COUNTER: AtomicU32 = AtomicU32::new(0);

struct Site {
    dir: PathBuf,
}

impl Site {
    /// A small valid site: a root index, one group with an index, and one page the index links.
    fn new(name: &str) -> Site {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir =
            std::env::temp_dir().join(format!("docs-style-{name}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let site = Site { dir };
        site.write("_index.md", &page("Docs", "[Start](start/_index.md)\n"));
        site.write("start/_index.md", &page("Start", "[Install](install.md)\n"));
        site.write(
            "start/install.md",
            &page("Install", "Run the thing.\n\n## Steps\n\nGo.\n"),
        );
        site
    }

    fn write(&self, rel: &str, text: &str) {
        let p = self.dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    fn check(&self) -> Vec<String> {
        xtask::docs::check_site(&self.dir, "0.7.0")
    }
}

impl Drop for Site {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn page(title: &str, body: &str) -> String {
    format!(
        "---\ntitle: \"{title}\"\nweight: 1\ndescription: \"About {title}.\"\nengine_version: \"0.7.0\"\n---\n\n{body}"
    )
}

fn has(findings: &[String], needle: &str) -> bool {
    findings.iter().any(|f| f.contains(needle))
}

#[test]
fn rejects_em_dash() {
    let site = Site::new("emdash");
    site.write("start/install.md", &page("Install", "One \u{2014} two.\n"));
    assert!(has(&site.check(), "em dash"), "{:?}", site.check());
}

#[test]
fn rejects_emoji() {
    let site = Site::new("emoji");
    site.write("start/install.md", &page("Install", "Nice \u{1F600}.\n"));
    assert!(has(&site.check(), "emoji"), "{:?}", site.check());
}

#[test]
fn rejects_hard_wrapped_paragraph() {
    let site = Site::new("wrap");
    site.write(
        "start/install.md",
        &page("Install", "First half of a\nsentence.\n"),
    );
    assert!(has(&site.check(), "hard-wrapped"), "{:?}", site.check());
}

#[test]
fn rejects_page_missing_from_its_group_index() {
    let site = Site::new("index");
    site.write("start/extra.md", &page("Extra", "Hi.\n"));
    assert!(has(&site.check(), "extra.md"), "{:?}", site.check());
}
