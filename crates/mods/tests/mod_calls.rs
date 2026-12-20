//! MD-10b, conformance test 12: a call's commands, store writes, events and logs commit in order; a mod that
//! fails leaves nothing behind and is never called again, and later mods still run (mods and runtime content
//! contract, rules 20, 22 and 24).

use content::{ContentSet, Limits, Pack};
use game::TickCtx;
use mods::{Command, FaultKind, ModApi, ModHost, ModView};

fn api() -> ModApi {
    ModApi::new(1)
        .hook("on_tick", &[], false, "")
        .hook("score", &["base"], true, "")
        .fact("x", "")
        .table("foes", &["hp"], 2, "")
        .command("spawn", &["kind", "x"], "")
}

const WRITER: &str = r#"(module
  (import "linterna" "get" (func $get (param i32) (result i64)))
  (import "linterna" "set" (func $set (param i32 i64)))
  (import "linterna" "emit" (func $emit (param i32 i32)))
  (import "linterna" "log" (func $log (param i32 i32)))
  (import "fact" "x" (func $x (result i64)))
  (import "table" "foes.hp" (func $hp (param i32) (result i64)))
  (import "command" "spawn" (func $spawn (param i64 i64)))
  (memory (export "memory") 1)
  (data (i32.const 8) "hello")
  (func (export "on_tick")
    (call $set (i32.const 1) (i64.add (call $get (i32.const 1)) (i64.const 1)))
    (call $set (i32.const 3) (i64.const 42))
    (call $spawn (call $get (i32.const 3)) (call $x))
    (call $set (i32.const 3) (i64.const 0))
    (call $spawn (call $get (i32.const 3)) (call $hp (i32.const 1)))
    (call $emit (i32.const 5) (i32.const 9))
    (call $log (i32.const 8) (i32.const 5)))
  (func (export "score") (param i64) (result i64) (i64.mul (local.get 0) (i64.const 2))))"#;

const FAILER: &str = r#"(module
  (import "linterna" "set" (func $set (param i32 i64)))
  (import "command" "spawn" (func $spawn (param i64 i64)))
  (func (export "on_tick")
    (call $set (i32.const 1) (i64.const 1))
    (call $spawn (i64.const 1) (i64.const 1))
    unreachable))"#;

const LATER: &str = r#"(module
  (import "command" "spawn" (func $spawn (param i64 i64)))
  (func (export "on_tick") (call $spawn (i64.const 3) (i64.const 4))))"#;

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

fn view(api: &ModApi) -> ModView {
    let mut view = ModView::new(api);
    view.set_fact(0, 11);
    for hp in [5, 6, 7] {
        view.push_row(0, &[hp]);
    }
    assert_eq!(view.dropped(), 1, "the third row is past max_rows");
    view
}

#[test]
fn buffers_commit_in_order_and_a_failure_leaves_nothing() {
    let (api, content) = (api(), set(&[WRITER, FAILER, LATER]));
    let mut host = ModHost::new(&api, &content);
    assert_eq!(host.slots().len(), 3);
    let mut ctx = TickCtx::new(7, 10).with_content(content.clone());
    let out = host.call(&api, &mut ctx, "on_tick", &[], &view(&api));
    let spawn = |slot, args: [i64; 2]| Command {
        slot,
        kind: 0,
        args: [args[0], args[1], 0, 0],
    };
    assert_eq!(
        out.commands,
        [spawn(0, [42, 11]), spawn(0, [0, 6]), spawn(2, [3, 4])]
    );
    assert_eq!(out.faulted, [1]);
    assert_eq!(
        host.store(0).unwrap().iter().collect::<Vec<_>>(),
        [(&1, &1)]
    );
    assert!(
        host.store(1).unwrap().is_empty(),
        "the failed call's write is discarded"
    );
    let fault = host.fault(1).unwrap();
    assert_eq!((fault.tick, fault.kind), (10, FaultKind::Trap));
    let events: Vec<_> = ctx
        .events()
        .iter()
        .map(|e| (e.kind, e.id, e.value))
        .collect();
    assert_eq!(
        events,
        [
            ("mod", 5, 9),
            ("mod_fault", 1, FaultKind::Trap.code() as i32)
        ]
    );
    assert_eq!(ctx.mod_logs(), [(0, "hello".to_string())]);

    let mut ctx = TickCtx::new(7, 11).with_content(content);
    let out = host.call(&api, &mut ctx, "on_tick", &[], &view(&api));
    assert!(out.faulted.is_empty());
    assert!(
        out.commands.iter().all(|c| c.slot != 1),
        "a faulted mod is not called again"
    );
    assert_eq!(host.store(0).unwrap()[&1], 2);
}
