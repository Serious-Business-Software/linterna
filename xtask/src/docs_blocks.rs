//! Code blocks in the docs: `sh run` blocks are executed, `rust` blocks are compiled, the rest are listed.

use crate::docs::Page;
use std::path::Path;
use std::process::{Command, Stdio};

/// A fenced block: its page, the line of its opening fence, the info string and the code.
pub struct Block {
    pub rel: String,
    pub line: usize,
    pub info: String,
    pub code: String,
}

impl Block {
    /// The language and the flags after it (`rust,fragment` or `sh run`).
    fn parts(&self) -> (&str, Vec<&str>) {
        let mut t = self.info.split([' ', ',']).filter(|s| !s.is_empty());
        (t.next().unwrap_or(""), t.collect())
    }

    fn at(&self) -> String {
        format!("{}:{}", self.rel, self.line)
    }
}

/// Every fenced block of the pages, with line numbers counted from the top of each file.
pub fn blocks(pages: &[Page]) -> Vec<Block> {
    let mut out = Vec::new();
    for p in pages {
        let mut open: Option<Block> = None;
        for (i, l) in p.text.lines().enumerate() {
            if let Some(info) = l.trim_start().strip_prefix("```") {
                match open.take() {
                    Some(b) => out.push(b),
                    None => {
                        open = Some(Block {
                            rel: p.rel.clone(),
                            line: i + 1,
                            info: info.trim().to_string(),
                            code: String::new(),
                        })
                    }
                }
            } else if let Some(b) = open.as_mut() {
                b.code.push_str(l);
                b.code.push('\n');
            }
        }
    }
    out
}

/// What the block checks found: `problems` fail the check, `unchecked` lists code nothing verified.
#[derive(Default)]
pub struct BlockReport {
    pub problems: Vec<String>,
    pub unchecked: Vec<String>,
}

/// Runs `sh run` blocks in `root` (a scratch checkout) and compiles `rust` blocks against its `crates/linterna`.
pub fn check_blocks(pages: &[Page], root: &Path) -> BlockReport {
    let mut report = BlockReport::default();
    let mut rust = Vec::new();
    for b in blocks(pages) {
        let (lang, flags) = b.parts();
        match (lang, flags.as_slice()) {
            ("sh" | "bash", f) if f.contains(&"run") => run_sh(&b, root, &mut report),
            ("sh" | "bash", _) => report
                .unchecked
                .push(format!("{}: {lang} block not run", b.at())),
            ("rust", []) => rust.push(b),
            ("rust", f) if f.contains(&"fragment") => {}
            ("rust", _) => report
                .unchecked
                .push(format!("{}: rust block not compiled", b.at())),
            _ => {}
        }
    }
    compile(&rust, root, &mut report);
    report
}

fn run_sh(b: &Block, root: &Path, report: &mut BlockReport) {
    let out = Command::new("sh")
        .args(["-ec", &b.code])
        .current_dir(root)
        .stdin(Stdio::null())
        .output();
    match out {
        Ok(o) if o.status.success() => {}
        Ok(o) => report.problems.push(format!(
            "{}: sh run block exited with {}: {}",
            b.at(),
            o.status,
            String::from_utf8_lossy(&o.stderr)
                .lines()
                .last()
                .unwrap_or("")
        )),
        Err(e) => report
            .problems
            .push(format!("{}: sh run block did not start: {e}", b.at())),
    }
}

/// The optional 3D features the pages show, on top of the defaults.
const DOCS_FEATURES: [&str; 4] = ["d3", "skel3d", "physics3d", "nav3d"];

/// The manifest line for `tree`'s `linterna` with the 3D features it has; a tree older than 3D has none.
pub fn linterna_dependency(tree: &Path) -> String {
    let dir = tree.join("crates/linterna");
    let manifest = std::fs::read_to_string(dir.join("Cargo.toml")).unwrap_or_default();
    let has = |f: &str| manifest.lines().any(|l| l.starts_with(&format!("{f} = [")));
    let features: Vec<&str> = DOCS_FEATURES.into_iter().filter(|f| has(f)).collect();
    format!(
        "linterna = {{ path = {:?}, features = {features:?} }}",
        dir.display().to_string()
    )
}

/// Compiles every block as a `no_run` doc-test of a scratch crate that depends on the checkout's `linterna`.
fn compile(blocks: &[Block], root: &Path, report: &mut BlockReport) {
    if blocks.is_empty() {
        return;
    }
    let dir = crate::docs::unique_temp("docs-rust");
    // `create_dir` fails if the path exists, so a planted folder is never reused.
    std::fs::create_dir(&dir).unwrap();
    std::fs::create_dir(dir.join("src")).unwrap();
    // A whole game derives its state's and config's traits, as a new game's own manifest lets it.
    let whole = blocks.iter().any(|b| b.code.contains("schemars::"));
    let derives = "serde = { version = \"1\", features = [\"derive\"] }\nschemars = \"1\"\n";
    let manifest = format!(
        "[package]\nname = \"docs_check\"\nversion = \"0.0.0\"\nedition = \"2024\"\n\n[dependencies]\n{}\n{}\n[workspace]\n",
        linterna_dependency(root),
        if whole { derives } else { "" }
    );
    std::fs::write(dir.join("Cargo.toml"), manifest).unwrap();
    let mut lib = String::new();
    for (i, b) in blocks.iter().enumerate() {
        lib.push_str("/// ```no_run\n");
        for l in b.code.lines() {
            lib.push_str(&format!("/// {l}\n"));
        }
        lib.push_str(&format!("/// ```\npub fn b{i}() {{}}\n\n"));
    }
    std::fs::write(dir.join("src/lib.rs"), lib).unwrap();
    let target = crate::docs_cache::build_dir(root).unwrap_or_else(|| dir.join("target"));
    let out = Command::new("cargo")
        .args(["test", "--doc", "--quiet"])
        .current_dir(&dir)
        .env("CARGO_TARGET_DIR", target)
        .env_remove("RUSTFLAGS")
        .output();
    match out {
        Ok(o) if o.status.success() => {}
        Ok(o) => {
            let text = String::from_utf8_lossy(&o.stdout).to_string()
                + &String::from_utf8_lossy(&o.stderr);
            let mut any = false;
            for (i, b) in blocks.iter().enumerate() {
                if text.contains(&format!("src/lib.rs - b{i} ")) {
                    report
                        .problems
                        .push(format!("{}: rust block does not compile", b.at()));
                    any = true;
                }
            }
            if !any {
                let tail: Vec<&str> = text.lines().rev().take(8).collect();
                report
                    .problems
                    .push(format!("rust blocks: cargo failed: {}", tail.join(" | ")));
            }
        }
        Err(e) => report
            .problems
            .push(format!("rust blocks: cargo did not start: {e}")),
    }
    let _ = std::fs::remove_dir_all(&dir);
}
