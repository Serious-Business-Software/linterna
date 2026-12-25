//! What the tests of saved tools and the mailbox share: a folder of its own for each call, and small tools.
#![allow(dead_code)] // Each test file uses its own part of this.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use tools::Tool;

/// A folder removed when dropped.
pub struct Dir(pub PathBuf);

impl Dir {
    pub fn new() -> Dir {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("tools-shelf-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Dir(dir)
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    pub fn write(&self, name: &str, text: &str) {
        let path = self.path(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    pub fn text(&self, name: &str) -> String {
        std::fs::read_to_string(self.path(name)).unwrap()
    }

    /// The names in the folder `name`, sorted; none when it is missing.
    pub fn names(&self, name: &str) -> Vec<String> {
        names(&self.path(name))
    }
}

fn names(dir: &Path) -> Vec<String> {
    let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
    let mut names: Vec<_> = entries
        .map(|e| e.file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A tool of `game` with one toggle.
pub fn tool(title: &str, game: &str) -> Tool {
    let blocks = r#"[{"toggle": "/on"}]"#;
    let text = format!(r#"{{"title": "{title}", "game": "{game}", "blocks": {blocks}}}"#);
    Tool::parse(&text).unwrap()
}
