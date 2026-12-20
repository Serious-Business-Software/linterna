//! MD-11, conformance test 13: fuel per call, per mod per tick and for all mods per tick, recursion, memory,
//! commands, store keys, table rows and log bounds each stop a mod without a panic, and the game ticks on (mods
//! and runtime content contract, rules 21, 22 and 31).

use content::{ContentSet, Limits, Pack};
use game::TickCtx;
use mods::{FaultKind, ModApi, ModHost, ModLimits, ModView};

/// Loops `n` times (the fact), spending 10 fuel per iteration (2,050 for none, the charge included), then counts
/// its calls in store key 0.
const WORKER: &str = r#"(module
  (import "fact" "n" (func $n (result i64)))
  (import "linterna" "get" (func $get (param i32) (result i64)))
  (import "linterna" "set" (func $set (param i32 i64)))
  (func (export "on_tick") (local $i i64)
    (block $done (loop $next
      (br_if $done (i64.ge_s (local.get $i) (call $n)))
      (local.set $i (i64.add (local.get $i) (i64.const 1)))
      (br $next)))
    (call $set (i32.const 0) (i64.add (call $get (i32.const 0)) (i64.const 1)))))"#;

/// Spends 2,642 fuel (a 2,024 charge and 618 of work) and counts its calls.
const HONEST: &str = r#"(module
  (import "linterna" "get" (func $get (param i32) (result i64)))
  (import "linterna" "set" (func $set (param i32 i64)))
  (func (export "on_tick") (local $i i32)
    (block $done (loop $next
      (br_if $done (i32.ge_s (local.get $i) (i32.const 60)))
      (local.set $i (i32.add (local.get $i) (i32.const 1)))
      (br $next)))
    (call $set (i32.const 0) (i64.add (call $get (i32.const 0)) (i64.const 1)))))"#;

fn api(limits: ModLimits) -> ModApi {
    ModApi::new(1)
        .hook("on_tick", &[], false, "")
        .fact("n", "")
        .table("foes", &["hp"], 4, "")
        .command("spawn", &[], "")
        .limits(limits)
}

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

fn tick(host: &mut ModHost, api: &ModApi, content: &ContentSet, t: u32, n: i64) -> mods::Outcome {
    let mut view = ModView::new(api);
    view.set_fact(0, n);
    host.call(
        api,
        &mut TickCtx::new(1, t).with_content(content.clone()),
        "on_tick",
        &[],
        &view,
    )
}

fn kind(host: &ModHost, slot: usize) -> Option<FaultKind> {
    host.fault(slot).map(|f| f.kind)
}

#[test]
fn an_endless_loop_runs_out_of_fuel() {
    let api = api(ModLimits::DEFAULT);
    let content = set(&[
        r#"(module (func (export "on_tick") (loop $l (br $l))))"#,
        HONEST,
    ]);
    let mut host = ModHost::new(&api, &content);
    let out = tick(&mut host, &api, &content, 0, 0);
    assert_eq!(
        (kind(&host, 0), out.faulted),
        (Some(FaultKind::OutOfFuel), vec![0])
    );
    assert_eq!(host.store(1).unwrap()[&0], 1, "the next mod still runs");
}

#[test]
fn the_per_mod_tick_budget_resets_each_tick() {
    let limits = ModLimits {
        fuel_per_call: 20_000,
        fuel_per_tick: 30_000,
        ..ModLimits::DEFAULT
    };
    let api = api(limits);
    let content = set(&[WORKER]);
    let mut host = ModHost::new(&api, &content);
    for t in 0..5 {
        tick(&mut host, &api, &content, t, 1300);
        assert_eq!(
            kind(&host, 0),
            None,
            "one call of 15,050 units per tick fits every tick"
        );
    }
    tick(&mut host, &api, &content, 5, 1300);
    let out = tick(&mut host, &api, &content, 5, 1300);
    assert_eq!(
        (kind(&host, 0), out.faulted),
        (Some(FaultKind::TickBudget), vec![0])
    );
    assert_eq!(host.store(0).unwrap()[&0], 6);
}

#[test]
fn a_hungry_mod_leaves_later_mods_skipped_not_faulted() {
    let limits = ModLimits {
        fuel_per_call: 200_000,
        fuel_per_tick: 200_000,
        fuel_per_tick_total: 150_000,
        ..ModLimits::DEFAULT
    };
    let api = api(limits);
    let content = set(&[WORKER, HONEST, HONEST]);
    let mut host = ModHost::new(&api, &content);
    // 147,550 spent leaves 2,450: the first honest mod pays its charge but runs out of the shared fuel mid-call,
    // and the second cannot pay its charge.
    let out = tick(&mut host, &api, &content, 0, 14_550);
    assert_eq!(out.skipped, [1, 2]);
    assert_eq!(host.fuel(0), Some((0, 147_550)));
    assert!(out.faulted.is_empty());
    assert_eq!(
        (kind(&host, 1), host.store(1).unwrap().get(&0)),
        (None, None)
    );
    let out = tick(&mut host, &api, &content, 1, 0);
    assert!(out.skipped.is_empty() && out.faulted.is_empty());
    assert_eq!(
        host.store(1).unwrap()[&0],
        1,
        "the honest mod runs the next tick"
    );
    assert_eq!(host.store(2).unwrap()[&0], 1);
}

#[test]
fn recursion_memory_and_host_limits_fault() {
    let limits = ModLimits {
        commands_per_call: 2,
        store_keys: 2,
        ..ModLimits::DEFAULT
    };
    let api = api(limits);
    let deep = r#"(module (func $f (export "on_tick") (call $f)))"#;
    let grow = r#"(module (import "linterna" "set" (func $set (param i32 i64))) (memory 1)
      (func (export "on_tick") (call $set (i32.const 0) (i64.extend_i32_s (memory.grow (i32.const 10))))))"#;
    let commands = r#"(module (import "command" "spawn" (func $s))
      (func (export "on_tick") (call $s) (call $s) (call $s)))"#;
    let keys = r#"(module (import "linterna" "set" (func $set (param i32 i64)))
      (func (export "on_tick") (call $set (i32.const 1) (i64.const 1)) (call $set (i32.const 2) (i64.const 1))
        (call $set (i32.const 1) (i64.const 5)) (call $set (i32.const 3) (i64.const 1))))"#;
    let row = r#"(module (import "table" "foes.hp" (func $hp (param i32) (result i64)))
      (func (export "on_tick") (drop (call $hp (i32.const 0)))))"#;
    let log = r#"(module (import "linterna" "log" (func $log (param i32 i32))) (memory (export "memory") 1)
      (func (export "on_tick") (call $log (i32.const 65530) (i32.const 10))))"#;
    let content = set(&[deep, grow, commands, keys, row, log, HONEST]);
    let mut host = ModHost::new(&api, &content);
    let out = tick(&mut host, &api, &content, 3, 0);
    assert_eq!(out.faulted, [0, 2, 3, 4, 5]);
    assert_eq!(kind(&host, 0), Some(FaultKind::Trap));
    assert_eq!(
        host.store(1).unwrap()[&0],
        -1,
        "memory.grow past the limit returns -1"
    );
    assert_eq!(kind(&host, 2), Some(FaultKind::Limit));
    assert!(
        host.fault(2)
            .unwrap()
            .reason
            .contains("more than 2 commands")
    );
    assert_eq!(kind(&host, 3), Some(FaultKind::Limit));
    assert!(host.fault(3).unwrap().reason.contains("more than 2 keys"));
    assert_eq!(kind(&host, 4), Some(FaultKind::Trap));
    assert!(
        host.fault(5)
            .unwrap()
            .reason
            .contains("outside its exported memory")
    );
    assert_eq!(
        host.store(6).unwrap()[&0],
        1,
        "the game and its other mods tick on"
    );
}
