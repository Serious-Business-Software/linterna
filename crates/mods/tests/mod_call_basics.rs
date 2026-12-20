//! MD-10a3: calls run each live mod that exports the hook, in load order; store writes commit only when the call
//! succeeds, and a mod that fails is faulted at that tick and never called again (mods and runtime content
//! contract, rules 20 and 22).

use content::{ContentSet, Limits, Pack};
use game::TickCtx;
use mods::{FaultKind, ModApi, ModHost, ModView};

fn api() -> ModApi {
    ModApi::new(1)
        .hook("on_tick", &[], false, "")
        .hook("score", &["base"], true, "")
        .fact("x", "")
}

const COUNTER: &str = r#"(module
  (import "linterna" "get" (func $get (param i32) (result i64)))
  (import "linterna" "set" (func $set (param i32 i64)))
  (import "linterna" "tick" (func $tick (result i32)))
  (import "fact" "x" (func $x (result i64)))
  (func (export "on_tick")
    (call $set (i32.const 1) (i64.add (call $get (i32.const 1)) (i64.const 1)))
    (call $set (i32.const 2) (i64.const 5))
    (call $set (i32.const 3) (i64.add (call $get (i32.const 2)) (call $x)))
    (call $set (i32.const 2) (i64.const 0))
    (call $set (i32.const 4) (i64.extend_i32_u (call $tick))))
  (func (export "score") (param i64) (result i64) (i64.mul (local.get 0) (i64.const 2))))"#;

const FAILER: &str = r#"(module
  (import "linterna" "set" (func $set (param i32 i64)))
  (func (export "on_tick") (call $set (i32.const 1) (i64.const 1)) unreachable))"#;

const QUIET: &str = r#"(module (func (export "unrelated")))"#;

fn set(mods: &[&str]) -> ContentSet {
    let entries: Vec<String> = (0..mods.len())
        .map(|i| format!(r#"{{"name":"m{i}","module":"m{i}.wasm","api":1}}"#))
        .collect();
    let manifest = format!(
        r#"{{"format":1,"id":"p","version":"1.0.0","game":"g","title":"T","mods":[{}]}}"#,
        entries.join(",")
    );
    let files = mods
        .iter()
        .enumerate()
        .map(|(i, w)| (format!("m{i}.wasm"), wat::parse_str(w).unwrap()))
        .collect();
    let pack = Pack::from_files("p", manifest.as_bytes(), files, &Limits::DEFAULT).unwrap();
    ContentSet::new("g", vec![pack], &Limits::DEFAULT).unwrap()
}

fn entries(host: &ModHost, slot: usize) -> Vec<(i32, i64)> {
    host.store(slot)
        .unwrap()
        .iter()
        .map(|(&k, &v)| (k, v))
        .collect()
}

#[test]
fn writes_commit_and_a_failure_leaves_nothing() {
    let (api, content) = (api(), set(&[FAILER, COUNTER, QUIET]));
    let mut host = ModHost::new(&api, &content);
    let mut view = ModView::new(&api);
    view.set_fact(0, 30);
    let mut ctx = TickCtx::new(7, 12).with_content(content.clone());
    let out = host.call(&api, &mut ctx, "on_tick", &[], &view);
    assert_eq!(out.faulted, [0]);
    assert!(
        host.store(0).unwrap().is_empty(),
        "the failed call's write is discarded"
    );
    let fault = host.fault(0).unwrap();
    assert_eq!((fault.tick, fault.kind), (12, FaultKind::Trap));
    assert_eq!(
        entries(&host, 1),
        [(1, 1), (3, 35), (4, 12)],
        "a later mod still runs and reads its own writes"
    );
    let events: Vec<_> = ctx
        .events()
        .iter()
        .map(|e| (e.kind, e.id, e.value))
        .collect();
    assert_eq!(events, [("mod_fault", 0, FaultKind::Trap.code() as i32)]);
    assert_eq!(
        host.fuel(2),
        Some((0, 0)),
        "a mod without the hook is not called"
    );

    let mut ctx = TickCtx::new(7, 13).with_content(content);
    let out = host.call(&api, &mut ctx, "on_tick", &[], &view);
    assert!(
        out.faulted.is_empty() && ctx.events().is_empty(),
        "a faulted mod is not called again"
    );
    assert_eq!(entries(&host, 1), [(1, 2), (3, 35), (4, 13)]);
}

#[test]
fn a_returning_hook_gives_each_mods_value() {
    let (api, content) = (api(), set(&[QUIET, COUNTER]));
    let mut host = ModHost::new(&api, &content);
    let mut ctx = TickCtx::new(1, 0).with_content(content);
    let out = host.call(&api, &mut ctx, "score", &[21], &ModView::new(&api));
    assert_eq!(out.results, [(1, 42)]);
}

#[test]
fn no_mods_means_nothing_happens() {
    let api = api();
    let mut host = ModHost::none();
    let mut ctx = TickCtx::new(1, 0);
    let out = host.call(&api, &mut ctx, "on_tick", &[], &ModView::new(&api));
    assert_eq!(out, Default::default());
    assert!(ctx.events().is_empty());
}
