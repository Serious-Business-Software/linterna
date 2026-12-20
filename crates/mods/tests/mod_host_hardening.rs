//! MD-17 (security review, findings 4 and 5): a mod's log lines lose their control characters (tab kept), and a
//! saved host holding more store keys than the game allows faults that mod with `Host` before it runs (mods and
//! runtime content contract, rules 22 and 24).

use content::{ContentSet, Limits, Pack};
use game::TickCtx;
use mods::{FaultKind, ModApi, ModHost, ModLimits, ModView};
use serde_json::{Map, Value};

const LOGGER: &str = r#"(module
  (import "linterna" "log" (func $log (param i32 i32)))
  (import "linterna" "set" (func $set (param i32 i64)))
  (memory (export "memory") 1)
  (data (i32.const 0) "\1b[31mred\07\tok\0d\0a\c2\9b2J")
  (func (export "on_tick") (call $log (i32.const 0) (i32.const 18)) (call $set (i32.const 0) (i64.const 1))))"#;

fn api(store_keys: u32) -> ModApi {
    let limits = ModLimits {
        store_keys,
        ..ModLimits::DEFAULT
    };
    ModApi::new(1)
        .hook("on_tick", &[], false, "")
        .limits(limits)
}

fn content() -> ContentSet {
    let manifest = r#"{"format":1,"id":"p","version":"1.0.0","game":"g","title":"T","mods":[{"name":"m","module":"m.wasm","api":1}]}"#;
    let files = vec![("m.wasm".to_string(), wat::parse_str(LOGGER).unwrap())];
    let pack = Pack::from_files("p", manifest.as_bytes(), files, &Limits::DEFAULT).unwrap();
    ContentSet::new("g", vec![pack], &Limits::DEFAULT).unwrap()
}

fn call(host: &mut ModHost, api: &ModApi, ctx: &mut TickCtx) -> mods::Outcome {
    host.call(api, ctx, "on_tick", &[], &ModView::new(api))
}

#[test]
fn log_lines_lose_control_characters_but_tabs() {
    let api = api(8);
    let mut host = ModHost::new(&api, &content());
    let mut ctx = TickCtx::new(1, 0).with_content(content());
    call(&mut host, &api, &mut ctx);
    assert_eq!(host.fault(0), None);
    assert_eq!(ctx.mod_logs(), [(0, "[31mred\tok2J".to_string())]);
}

#[test]
fn a_saved_store_past_the_games_limit_faults_the_mod() {
    let api = api(8);
    let mut json = serde_json::to_value(ModHost::new(&api, &content())).unwrap();
    let store: Map<String, Value> = (1..=9).map(|k| (k.to_string(), Value::from(k))).collect();
    json["slots"][0]["store"] = Value::Object(store);
    let mut host: ModHost = serde_json::from_value(json).unwrap();
    let out = call(
        &mut host,
        &api,
        &mut TickCtx::new(1, 3).with_content(content()),
    );
    assert_eq!(out.faulted, [0]);
    let fault = host.fault(0).unwrap();
    assert_eq!(fault.kind, FaultKind::Host);
    assert!(fault.reason.contains("9 store keys"), "{}", fault.reason);
    assert!(
        !host.store(0).unwrap().contains_key(&0),
        "the mod never ran"
    );
}
