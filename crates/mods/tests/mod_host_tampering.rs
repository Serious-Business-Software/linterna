//! MD-11, conformance test 14: a deserialized host that disagrees with the loaded mods faults them all with
//! `Host`; impossible stores and fuel records do not deserialize; a spent budget never overflows (mods and runtime
//! content contract, rules 20 and 22).

use content::{ContentSet, Limits, Pack};
use game::TickCtx;
use mods::{FaultKind, ModApi, ModHost, ModLimits, ModView};
use serde_json::{Value, json};

const MOD: &str = r#"(module (import "linterna" "set" (func $set (param i32 i64)))
  (func (export "on_tick") (call $set (i32.const 0) (i64.const 1))))"#;

fn api() -> ModApi {
    ModApi::new(1).hook("on_tick", &[], false, "")
}

fn content() -> ContentSet {
    let manifest = r#"{"format":1,"id":"p","version":"1.0.0","game":"g","title":"T","mods":[
      {"name":"a","module":"m.wasm","api":1},{"name":"b","module":"m.wasm","api":1}]}"#;
    let files = vec![("m.wasm".to_string(), wat::parse_str(MOD).unwrap())];
    let pack = Pack::from_files("p", manifest.as_bytes(), files, &Limits::DEFAULT).unwrap();
    ContentSet::new("g", vec![pack], &Limits::DEFAULT).unwrap()
}

fn json_of(host: &ModHost) -> Value {
    serde_json::to_value(host).unwrap()
}

fn call(host: &mut ModHost, t: u32) -> mods::Outcome {
    let api = api();
    host.call(
        &api,
        &mut TickCtx::new(1, t).with_content(content()),
        "on_tick",
        &[],
        &ModView::new(&api),
    )
}

#[test]
fn a_host_that_disagrees_with_its_mods_faults_them_all() {
    let good = json_of(&ModHost::new(&api(), &content()));
    let mut fewer = good.clone();
    fewer["slots"].as_array_mut().unwrap().pop();
    let mut renamed = good.clone();
    renamed["slots"][1]["name"] = "c".into();
    let mut rehashed = good.clone();
    rehashed["slots"][0]["module_hash"] = "00".repeat(32).into();
    for tampered in [fewer, renamed, rehashed] {
        let mut host: ModHost = serde_json::from_value(tampered).unwrap();
        let out = call(&mut host, 4);
        assert_eq!(out.faulted.len(), host.slots().len());
        assert!((0..host.slots().len()).all(|i| host.fault(i).unwrap().kind == FaultKind::Host));
        assert!(
            out.commands.is_empty()
                && (0..host.slots().len()).all(|i| host.store(i).unwrap().is_empty())
        );
    }
}

#[test]
fn impossible_records_do_not_deserialize() {
    let good = json_of(&ModHost::new(&api(), &content()));
    let mut zero = good.clone();
    zero["slots"][0]["store"] = json!({"3": 0});
    let mut many = good.clone();
    many["slots"][0]["store"] = (1..=65_537).map(|k| (k.to_string(), json!(1))).collect();
    let mut own = good.clone();
    own["slots"][0]["fuel"] = json!([2, ModLimits::MAX.fuel_per_tick + 1]);
    let mut total = good.clone();
    total["total"] = json!([2, ModLimits::MAX.fuel_per_tick_total + 1]);
    let mut tick = good.clone();
    tick["total"] = json!([u64::from(u32::MAX) + 1, 0]);
    for bad in [zero, many, own, total, tick] {
        assert!(serde_json::from_value::<ModHost>(bad).is_err());
    }
    let fine: ModHost = serde_json::from_value(good).unwrap();
    assert_eq!(fine, ModHost::new(&api(), &content()));
}

#[test]
fn a_spent_budget_runs_on_without_overflow() {
    let mut spent = json_of(&ModHost::new(&api(), &content()));
    let max = ModLimits::MAX;
    spent["slots"][0]["fuel"] = json!([9, max.fuel_per_tick]);
    spent["total"] = json!([9, max.fuel_per_tick_total]);
    let mut host: ModHost = serde_json::from_value(spent).unwrap();
    let out = call(&mut host, 9);
    assert_eq!((out.skipped, out.faulted.is_empty()), (vec![0, 1], true));
    let out = call(&mut host, 10);
    assert!(out.skipped.is_empty() && out.faulted.is_empty());
    assert_eq!(host.store(0).unwrap()[&0], 1);
}

#[test]
fn a_cleared_fault_never_reaches_the_interpreter() {
    let manifest = r#"{"format":1,"id":"p","version":"1.0.0","game":"g","title":"T","mods":[
      {"name":"bad","module":"bad.wasm","api":1},{"name":"big","module":"big.wasm","api":1}]}"#;
    let bad =
        wat::parse_str(r#"(module (import "env" "x" (func)) (func (export "on_tick")))"#).unwrap();
    let big = wat::parse_str(r#"(module (memory 1) (func (export "on_tick")))"#).unwrap();
    let files = vec![("bad.wasm".to_string(), bad), ("big.wasm".to_string(), big)];
    let pack = Pack::from_files("p", manifest.as_bytes(), files, &Limits::DEFAULT).unwrap();
    let content = ContentSet::new("g", vec![pack], &Limits::DEFAULT).unwrap();
    let limits = ModLimits {
        fuel_per_call: 2_100,
        ..ModLimits::DEFAULT
    };
    let api = ModApi::new(1)
        .hook("on_tick", &[], false, "")
        .limits(limits);
    let mut json = json_of(&ModHost::new(&api, &content));
    assert_eq!(
        json["slots"][1]["fault"]["kind"], "Limit",
        "its charge is past a call's fuel"
    );
    json["slots"][0]["fault"] = Value::Null;
    json["slots"][1]["fault"] = Value::Null;
    let mut host: ModHost = serde_json::from_value(json).unwrap();
    let mut ctx = TickCtx::new(1, 2).with_content(content);
    let out = host.call(&api, &mut ctx, "on_tick", &[], &ModView::new(&api));
    assert_eq!(out.faulted, [0, 1]);
    assert_eq!(host.fault(0).unwrap().kind, FaultKind::Invalid);
    assert_eq!(host.fault(1).unwrap().kind, FaultKind::Limit);
}
