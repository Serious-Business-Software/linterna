//! `cargo xtask docs check`: static checks of the docs source pages.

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
            std::env::temp_dir().join(format!("docs-check-{name}-{}-{n}", std::process::id()));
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
fn accepts_a_valid_site() {
    let site = Site::new("valid");
    assert_eq!(site.check(), Vec::<String>::new());
}

#[test]
fn rejects_missing_front_matter() {
    let site = Site::new("nofm");
    site.write("start/install.md", "# Install\n\nNo front matter.\n");
    assert!(has(&site.check(), "front matter"), "{:?}", site.check());
}

#[test]
fn rejects_broken_anchor() {
    let site = Site::new("anchor");
    site.write(
        "start/install.md",
        &page(
            "Install",
            "See [steps](#nope) and [ok](#steps).\n\n## Steps\n\nGo.\n",
        ),
    );
    let f = site.check();
    assert!(has(&f, "#nope"), "{f:?}");
    assert!(!has(&f, "#steps"), "{f:?}");
}

#[test]
fn rejects_broken_page_link() {
    let site = Site::new("link");
    site.write(
        "start/install.md",
        &page("Install", "See [x](missing.md).\n"),
    );
    assert!(has(&site.check(), "missing.md"), "{:?}", site.check());
}

#[test]
fn rejects_wrong_engine_version() {
    let site = Site::new("version");
    site.write(
        "start/install.md",
        "---\ntitle: \"Install\"\nweight: 1\ndescription: \"d\"\nengine_version: \"0.6.0\"\n---\n\nHi.\n",
    );
    assert!(has(&site.check(), "engine_version"), "{:?}", site.check());
}

#[test]
fn rejects_todo_url_marker() {
    let site = Site::new("todo");
    site.write(
        "start/install.md",
        &page("Install", "Clone TODO(url) now.\n"),
    );
    assert!(has(&site.check(), "TODO(url)"), "{:?}", site.check());
}

#[test]
fn ignores_code_blocks_for_style_and_links() {
    let site = Site::new("fence");
    site.write(
        "start/install.md",
        &page(
            "Install",
            "```sh\nline one\nline two \u{2014} [x](nope.md)\n```\n",
        ),
    );
    assert_eq!(site.check(), Vec::<String>::new());
}
