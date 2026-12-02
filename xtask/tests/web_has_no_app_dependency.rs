//! The web player builds on the lean runtime, not the `linterna` tool, so the browser download carries no CLI, MCP
//! server or async runtime. The frozen web tests still use `app`, so it may stay a dev-dependency.

use std::path::Path;

fn table<'a>(manifest: &'a str, name: &str) -> Vec<&'a str> {
    let header = format!("[{name}]");
    manifest
        .lines()
        .skip_while(|l| l.trim() != header)
        .skip(1)
        .take_while(|l| !l.trim_start().starts_with('['))
        .collect()
}

#[test]
fn the_web_crate_does_not_depend_on_app() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../crates/web/Cargo.toml");
    let manifest = std::fs::read_to_string(&path).expect("read crates/web/Cargo.toml");
    let deps = table(&manifest, "dependencies");
    assert!(
        !deps.is_empty(),
        "no [dependencies] table in {}",
        path.display()
    );
    let keys: Vec<&str> = deps
        .iter()
        .filter_map(|l| l.split('=').next())
        .map(str::trim)
        .collect();
    assert!(
        keys.contains(&"runtime"),
        "web must depend on runtime: {keys:?}"
    );
    assert!(
        !keys.contains(&"app"),
        "web must not depend on app: {keys:?}"
    );
}
