//! MD-10a, conformance test 17 (`golden_fuel`): a reference module consumes an exact, committed amount of fuel,
//! and a loop stops at an exact iteration, so an interpreter update that changes fuel accounting fails here until
//! `mods::RUNTIME` is raised (mods and runtime content contract, rule 23).

use content::{ContentSet, Limits, Pack};
use game::TickCtx;
use mods::{FaultKind, ModApi, ModHost, ModLimits, ModView, RUNTIME};

const LOOP: &str = r#"(module
  (import "fact" "n" (func $n (result i64)))
  (import "linterna" "set" (func $set (param i32 i64)))
  (func (export "on_tick") (local $i i64) (local $sum i64)
    (block $done (loop $next
      (br_if $done (i64.ge_s (local.get $i) (call $n)))
      (local.set $sum (i64.add (local.get $sum) (i64.mul (local.get $i) (local.get $i))))
      (local.set $i (i64.add (local.get $i) (i64.const 1)))
      (br $next)))
    (call $set (i32.const 0) (local.get $sum))))"#;

fn api() -> ModApi {
    let limits = ModLimits {
        fuel_per_call: 20_000,
        ..ModLimits::DEFAULT
    };
    ModApi::new(1)
        .hook("on_tick", &[], false, "")
        .fact("n", "")
        .limits(limits)
}

fn content() -> ContentSet {
    let manifest = r#"{"format":1,"id":"p","version":"1.0.0","game":"g","title":"T","mods":[{"name":"m","module":"m.wasm","api":1}]}"#;
    let files = vec![("m.wasm".to_string(), wat::parse_str(LOOP).unwrap())];
    let pack = Pack::from_files("p", manifest.as_bytes(), files, &Limits::DEFAULT).unwrap();
    ContentSet::new("g", vec![pack], &Limits::DEFAULT).unwrap()
}

/// Runs the loop `n` times; the fuel spent, or `None` if it ran out.
fn run(n: i64) -> Option<u64> {
    let (api, content) = (api(), content());
    let mut host = ModHost::new(&api, &content);
    let mut view = ModView::new(&api);
    view.set_fact(0, n);
    let out = host.call(
        &api,
        &mut TickCtx::new(1, 5).with_content(content),
        "on_tick",
        &[],
        &view,
    );
    match host.fault(0) {
        Some(f) => {
            assert_eq!(
                (f.kind, out.faulted.as_slice()),
                (FaultKind::OutOfFuel, &[0][..])
            );
            None
        }
        None => Some(host.fuel(0).unwrap().1),
    }
}

#[test]
fn the_reference_module_spends_exact_fuel() {
    assert_eq!(RUNTIME, "abi1+wasmi2.0.6+cfg1");
    assert_eq!(run(0), Some(GOLDEN_ZERO));
    assert_eq!(run(100), Some(GOLDEN_HUNDRED));
    assert!(run(LAST_FITTING).is_some());
    assert_eq!(run(LAST_FITTING + 1), None);
}

/// The charge (2,000 + 8 * (2 imports + 1 function) = 2,024) plus 21 units of work.
const GOLDEN_ZERO: u64 = 2045;
/// 16 units per iteration.
const GOLDEN_HUNDRED: u64 = 3645;
/// The most iterations that fit in 20,000 units.
const LAST_FITTING: i64 = 1122;
