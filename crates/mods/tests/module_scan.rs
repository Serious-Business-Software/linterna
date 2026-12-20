//! MD-9b1, conformance test 11 (first part): modules are scanned and compiled once per content set; a bad one is
//! refused with a reason naming the problem and a good one beside it still loads (mods and runtime content
//! contract, rule 21).

use content::{ContentSet, Limits, Pack};
use mods::{FaultKind, ModApi, Rejection, check_all};
use proptest::prelude::*;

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

fn repeat(item: &str, n: usize) -> String {
    vec![item; n].join(" ")
}

#[test]
fn a_valid_mod_and_one_as_rust_emits_load() {
    assert_eq!(verdict(VALID), Ok(()));
    let rust_like = r#"(module (memory 1) (table 1 funcref) (func $f)
      (elem (i32.const 0) func $f)
      (func (export "on_tick") (memory.fill (i32.const 0) (i32.const 0) (i32.const 0))
        (drop (ref.null func)) (drop (i32.extend8_s (i32.const 1)))))"#;
    assert_eq!(verdict(rust_like), Ok(()));
}

#[test]
fn floats_simd_and_start_functions_are_refused() {
    refused(r#"(module (func (drop (f32.const 1))))"#, "floating point");
    refused(r#"(module (func (param f64)))"#, "floating point");
    refused(
        r#"(module (func (drop (v128.const i32x4 0 0 0 0))))"#,
        "does not compile",
    );
    refused(r#"(module (func $s) (start $s))"#, "does not compile");
}

#[test]
fn tables_are_capped() {
    refused(
        r#"(module (table 1 funcref) (table 1 funcref))"#,
        "more than one table",
    );
    refused(
        r#"(module (table 1025 funcref))"#,
        "table of 1025 elements, more than the limit of 1024",
    );
    assert_eq!(verdict(r#"(module (table 1024 funcref))"#), Ok(()));
}

#[test]
fn each_scan_cap_loads_at_the_cap_and_refuses_one_more() {
    // wasmi refuses modules whose functions average under 40 bytes, so each body has some substance.
    let body = repeat("(drop (i64.const 1099511627776))", 6);
    let funcs = |n| format!("(module {})", repeat(&format!("(func {body})"), n));
    assert_eq!(verdict(&funcs(4096)), Ok(()));
    refused(
        &funcs(4097),
        "declares 4097 functions, more than the limit of 4096",
    );
    let globals = |n| format!("(module {})", repeat("(global i32 (i32.const 0))", n));
    assert_eq!(verdict(&globals(1000)), Ok(()));
    refused(&globals(1001), "1001 globals");
    let items = |n| format!("(module (func $f) (elem func {}))", repeat("$f", n));
    assert_eq!(verdict(&items(4096)), Ok(()));
    refused(&items(4097), "4097 element items");
    let data = |n| {
        format!(
            "(module (memory 1) {})",
            repeat(r#"(data (i32.const 0) "")"#, n)
        )
    };
    assert_eq!(verdict(&data(1000)), Ok(()));
    refused(&data(1001), "1001 data segments");
    let imports = |n: usize| {
        let names: Vec<String> = (0..n)
            .map(|i| format!(r#"(import "fact" "f{i}" (func (result i64)))"#))
            .collect();
        format!("(module {})", names.join(" "))
    };
    let many = (0..257).fold(api(), |a, i| a.fact(&format!("f{i}"), ""));
    let at = wat::parse_str(imports(256)).unwrap();
    assert_eq!(verdict_bytes_in(&many, &at, 1), Ok(()));
    let over = wat::parse_str(imports(257)).unwrap();
    assert!(
        verdict_bytes_in(&many, &over, 1)
            .unwrap_err()
            .reason
            .contains("257 imports")
    );
}

#[test]
fn a_repeated_section_is_refused() {
    let types = [0x01, 0x04, 0x01, 0x60, 0x00, 0x00];
    let imports = [0x02, 0x07, 0x01, 0x01, b'a', 0x01, b'b', 0x00, 0x00];
    let bytes = [&b"\0asm\x01\0\0\0"[..], &types, &imports, &imports].concat();
    let rejection = verdict_bytes_in(&api(), &bytes, 1).unwrap_err();
    assert_eq!(rejection.reason, "the module repeats section 2");
}

#[test]
fn bytes_that_are_not_webassembly_are_refused() {
    let rejection = verdict_bytes_in(&api(), b"hello, world", 1).unwrap_err();
    assert!(
        rejection
            .reason
            .contains("is not a readable WebAssembly module (at byte"),
        "{rejection:?}"
    );
    let rejection = verdict_bytes_in(&api(), b"", 1).unwrap_err();
    assert_eq!(rejection.kind, FaultKind::Invalid);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]
    #[test]
    fn flipped_and_truncated_modules_never_panic(flips in prop::collection::vec((any::<usize>(), any::<u8>()), 0..8), cut in any::<usize>()) {
        let mut bytes = wat::parse_str(VALID).unwrap();
        for (at, value) in flips {
            let i = at % bytes.len();
            bytes[i] ^= value;
        }
        bytes.truncate(cut % (bytes.len() + 1));
        let verdicts = check_all(&api(), &set(&[(&bytes, 1)]));
        prop_assert_eq!(verdicts.len(), 1);
    }
}
