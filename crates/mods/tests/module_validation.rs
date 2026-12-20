//! MD-9b2, conformance test 11 (second part): modules are scanned, compiled and checked against the game's API; a bad one is
//! refused with a reason naming the problem and a good one beside it still loads (mods and runtime content
//! contract, rules 19 and 21).

use content::{ContentSet, Limits, Pack};
use mods::{FaultKind, ModApi, ModLimits, Rejection, check_all};

const VALID: &str = r#"(module
  (import "linterna" "tick" (func (result i32)))
  (import "linterna" "rand" (func (param i32 i32) (result i32)))
  (import "linterna" "log" (func (param i32 i32)))
  (import "fact" "x" (func (result i64)))
  (import "table" "foes.len" (func (result i32)))
  (import "table" "foes.hp" (func (param i32) (result i64)))
  (import "command" "spawn" (func (param i64)))
  (memory (export "memory") 1)
  (func (export "on_tick"))
  (func (export "score") (param i64) (result i64) (local.get 0)))"#;

fn api() -> ModApi {
    ModApi::new(2)
        .oldest(1)
        .hook("on_tick", &[], false, "")
        .hook("score", &["base"], true, "")
        .fact("x", "")
        .table("foes", &["hp"], 8, "")
        .command("spawn", &["kind"], "")
}

fn set(mods: &[(&[u8], u32)]) -> ContentSet {
    let entries: Vec<String> = (0..mods.len())
        .map(|i| {
            format!(
                r#"{{"name":"m{i}","module":"mods/m{i}.wasm","api":{}}}"#,
                mods[i].1
            )
        })
        .collect();
    let manifest = format!(
        r#"{{"format":1,"id":"p","version":"1.0.0","game":"g","title":"T","mods":[{}]}}"#,
        entries.join(",")
    );
    let files = mods
        .iter()
        .enumerate()
        .map(|(i, (bytes, _))| (format!("mods/m{i}.wasm"), bytes.to_vec()))
        .collect();
    let pack = Pack::from_files("p", manifest.as_bytes(), files, &Limits::DEFAULT).unwrap();
    ContentSet::new("g", vec![pack], &Limits::DEFAULT).unwrap()
}

fn verdict_bytes_in(api: &ModApi, bytes: &[u8], version: u32) -> Result<(), Rejection> {
    let good = wat::parse_str(VALID).unwrap();
    let verdicts = check_all(api, &set(&[(bytes, version), (&good, 1)]));
    assert_eq!(verdicts[1], Ok(()), "the valid mod beside it loads");
    verdicts[0].clone()
}

fn verdict(wat: &str) -> Result<(), Rejection> {
    verdict_bytes_in(&api(), &wat::parse_str(wat).unwrap(), 1)
}

fn refused(wat: &str, needle: &str) {
    let rejection = verdict(wat).expect_err("refused");
    assert_eq!(rejection.kind, FaultKind::Invalid);
    assert!(
        rejection.reason.contains(needle),
        "{needle:?} not in {:?}",
        rejection.reason
    );
}

#[test]
fn imports_outside_the_api_are_refused() {
    refused(
        r#"(module (import "env" "fd_write" (func)))"#,
        "imports env.fd_write, which is not part of the Linterna mod API",
    );
    refused(
        r#"(module (import "linterna" "tick" (func (result i64))))"#,
        "imports linterna.tick as () -> (i64), but it is () -> (i32)",
    );
    refused(
        r#"(module (import "fact" "y" (func (result i64))))"#,
        "imports fact.y",
    );
    refused(
        r#"(module (import "command" "heal" (func (param i64))))"#,
        "imports command.heal",
    );
    refused(
        r#"(module (import "command" "spawn" (func)))"#,
        "imports command.spawn as",
    );
    refused(
        r#"(module (import "table" "foes.mp" (func (param i32) (result i64))))"#,
        "imports table.foes.mp",
    );
    refused(
        r#"(module (import "linterna" "mem" (memory 1)))"#,
        "not a function",
    );
    refused(
        r#"(module (import "linterna" "tick" (func (result i32))) (import "linterna" "tick" (func (result i32))))"#,
        "imports linterna.tick twice",
    );
}

#[test]
fn memory_data_hooks_and_versions_are_checked() {
    refused(
        r#"(module (memory 5))"#,
        "starts with 5 memory pages, more than the limit of 4",
    );
    refused(
        r#"(module (func (export "score") (param i64)))"#,
        "exports the hook score with the wrong type",
    );
    let small = api().limits(ModLimits {
        data_bytes: 16,
        ..ModLimits::DEFAULT
    });
    let data =
        wat::parse_str(r#"(module (memory 1) (data (i32.const 0) "0123456789abcdefg"))"#).unwrap();
    let rejection = verdict_bytes_in(&small, &data, 1).unwrap_err();
    assert!(
        rejection
            .reason
            .contains("17 bytes of data, more than the limit of 16"),
        "{rejection:?}"
    );
    let rejection = verdict_bytes_in(&api(), &wat::parse_str("(module)").unwrap(), 3).unwrap_err();
    assert_eq!(
        rejection.reason,
        "written for API 3; this game accepts 1 to 2"
    );
}

#[test]
fn a_module_too_costly_to_start_is_a_limit_fault() {
    let tight = api().limits(ModLimits {
        fuel_per_call: 1000,
        ..ModLimits::DEFAULT
    });
    let bytes = wat::parse_str("(module)").unwrap();
    let verdicts = check_all(&tight, &set(&[(&bytes, 1)]));
    let rejection = verdicts[0].clone().unwrap_err();
    assert_eq!(rejection.kind, FaultKind::Limit);
    assert_eq!(
        rejection.reason,
        "costs 2000 fuel to start, more than a call's 1000"
    );
}
