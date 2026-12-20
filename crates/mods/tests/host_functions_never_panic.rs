//! MD-10b, conformance test 15: a mod that passes arbitrary arguments to every ABI 1 function either commits or
//! faults; no argument panics the host (mods and runtime content contract, rule 22).

use content::{ContentSet, Limits, Pack};
use game::TickCtx;
use mods::{ModApi, ModHost, ModView};
use proptest::prelude::*;

const EVERYTHING: &str = r#"(module
  (import "linterna" "tick" (func $tick (result i32)))
  (import "linterna" "rand" (func $rand (param i32 i32) (result i32)))
  (import "linterna" "get" (func $get (param i32) (result i64)))
  (import "linterna" "set" (func $set (param i32 i64)))
  (import "linterna" "emit" (func $emit (param i32 i32)))
  (import "linterna" "log" (func $log (param i32 i32)))
  (import "fact" "a" (func $a (result i64)))
  (import "fact" "b" (func $b (result i64)))
  (import "fact" "n" (func $n (result i64)))
  (import "table" "foes.len" (func $len (result i32)))
  (import "table" "foes.hp" (func $hp (param i32) (result i64)))
  (import "command" "spawn" (func $spawn (param i64 i64)))
  (memory (export "memory") 1)
  (func (export "on_tick") (local $i i64)
    (block $done (loop $next
      (br_if $done (i64.ge_s (local.get $i) (i64.rem_u (call $n) (i64.const 300))))
      (drop (call $tick))
      (drop (call $rand (i32.wrap_i64 (call $a)) (i32.wrap_i64 (call $b))))
      (call $set (i32.wrap_i64 (call $a)) (i64.add (call $get (i32.wrap_i64 (call $b))) (local.get $i)))
      (call $emit (i32.wrap_i64 (call $a)) (i32.wrap_i64 (call $b)))
      (call $log (i32.wrap_i64 (call $a)) (i32.wrap_i64 (call $b)))
      (drop (call $hp (i32.wrap_i64 (i64.add (call $a) (local.get $i)))))
      (drop (call $len))
      (call $spawn (call $a) (call $b))
      (local.set $i (i64.add (local.get $i) (i64.const 1)))
      (br $next)))))"#;

fn api() -> ModApi {
    ModApi::new(1)
        .hook("on_tick", &[], false, "")
        .fact("a", "")
        .fact("b", "")
        .fact("n", "")
        .table("foes", &["hp"], 4, "")
        .command("spawn", &["kind", "x"], "")
}

fn content() -> ContentSet {
    let manifest = r#"{"format":1,"id":"p","version":"1.0.0","game":"g","title":"T","mods":[{"name":"m","module":"m.wasm","api":1}]}"#;
    let files = vec![("m.wasm".to_string(), wat::parse_str(EVERYTHING).unwrap())];
    let pack = Pack::from_files("p", manifest.as_bytes(), files, &Limits::DEFAULT).unwrap();
    ContentSet::new("g", vec![pack], &Limits::DEFAULT).unwrap()
}

#[test]
fn in_range_arguments_commit() {
    let (api, content) = (api(), content());
    let mut host = ModHost::new(&api, &content);
    let mut view = ModView::new(&api);
    for (i, v) in [1, 5, 1].into_iter().enumerate() {
        view.set_fact(i, v);
    }
    view.push_row(0, &[0]);
    view.push_row(0, &[9]);
    let mut ctx = TickCtx::new(3, 4).with_content(content);
    let out = host.call(&api, &mut ctx, "on_tick", &[], &view);
    assert_eq!(host.fault(0), None);
    assert_eq!(out.commands.len(), 1);
    assert_eq!(out.commands[0].args, [1, 5, 0, 0]);
    assert_eq!(ctx.events()[0].kind, "mod");
    assert_eq!(ctx.mod_logs().len(), 1);
}

proptest! {
    // Small values reach the success paths; arbitrary ones reach every refusal.
    #![proptest_config(ProptestConfig::with_cases(256))]
    #[test]
    fn every_call_commits_or_faults(a in prop_oneof![any::<i64>(), -2i64..6], b in prop_oneof![any::<i64>(), -2i64..80], n in prop_oneof![any::<i64>(), 0i64..3], rows in 0usize..5, tick in any::<u32>()) {
        let (api, content) = (api(), content());
        let mut host = ModHost::new(&api, &content);
        let mut view = ModView::new(&api);
        for (i, v) in [a, b, n].into_iter().enumerate() {
            view.set_fact(i, v);
        }
        for r in 0..rows {
            view.push_row(0, &[r as i64]);
        }
        let mut ctx = TickCtx::new(3, tick).with_content(content);
        let out = host.call(&api, &mut ctx, "on_tick", &[], &view);
        match host.fault(0) {
            Some(_) => {
                prop_assert_eq!(out.faulted, vec![0]);
                prop_assert!(out.commands.is_empty());
                prop_assert!(host.store(0).unwrap().is_empty());
            }
            None => prop_assert!(out.faulted.is_empty()),
        }
    }
}
