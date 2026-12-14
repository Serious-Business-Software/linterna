//! The browser build finds its wasm module from cargo's own JSON messages, so it follows `CARGO_TARGET_DIR` and
//! `build.target-dir` instead of assuming `<root>/target`.

use std::path::Path;
use xtask::web::wasm_artifact;

const RLIB: &str = r#"{"reason":"compiler-artifact","target":{"kind":["lib"],"name":"glam"},"filenames":["/x/libglam.rlib"]}"#;
const WASM: &str = r#"{"reason":"compiler-artifact","target":{"kind":["cdylib"],"name":"web"},"filenames":["/shared/cache/wasm32-unknown-unknown/release/web.wasm"]}"#;
const DONE: &str = r#"{"reason":"build-finished","success":true}"#;

#[test]
fn the_wasm_module_is_found_wherever_cargo_put_it() {
    let messages = format!("{RLIB}\nnot json\n{WASM}\n{DONE}\n");
    assert_eq!(
        wasm_artifact(&messages).as_deref(),
        Some(Path::new(
            "/shared/cache/wasm32-unknown-unknown/release/web.wasm"
        ))
    );
}

#[test]
fn no_module_or_two_modules_is_none() {
    assert_eq!(wasm_artifact(&format!("{RLIB}\n{DONE}\n")), None);
    assert_eq!(wasm_artifact(&format!("{WASM}\n{WASM}\n")), None);
}
