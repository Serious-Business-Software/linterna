//! MD-15 (security review, finding 1): the interpreter builds every export and type again on each call, so the scan
//! caps them (256 exports, 1,024 types) and the charge counts those past the first 16 of each (mods and runtime
//! content contract, rules 21 and 22).

use content::{ContentSet, Limits, Pack};
use game::TickCtx;
use mods::{FaultKind, ModApi, ModHost, ModView, check_all};

fn api() -> ModApi {
    ModApi::new(1).hook("on_tick", &[], false, "")
}

fn set(wat: &str) -> ContentSet {
    let manifest = r#"{"format":1,"id":"p","version":"1.0.0","game":"g","title":"T","mods":[{"name":"m","module":"m.wasm","api":1}]}"#;
    let files = vec![("m.wasm".to_string(), wat::parse_str(wat).unwrap())];
    let pack = Pack::from_files("p", manifest.as_bytes(), files, &Limits::DEFAULT).unwrap();
    ContentSet::new("g", vec![pack], &Limits::DEFAULT).unwrap()
}

/// A module whose `on_tick` does nothing, with `exports` exports in all and `types` distinct function types.
fn module(exports: usize, types: usize) -> String {
    let mut out = String::from("(module (func $f (export \"on_tick\"))");
    // Type `i` takes the binary digits of `i + 1` after its leading one as i32 (0) and i64 (1) parameters.
    for i in 1..types {
        let digits = format!("{:b}", i + 1);
        let params: String = digits[1..]
            .chars()
            .map(|d| if d == '0' { " i32" } else { " i64" })
            .collect();
        out.push_str(&format!(" (type (func (param{params})))"));
    }
    for i in 1..exports {
        out.push_str(&format!(" (export \"e{i}\" (func $f))"));
    }
    out.push(')');
    out
}

fn verdict(wat: &str) -> Result<(), mods::Rejection> {
    check_all(&api(), &set(wat)).remove(0)
}

/// The fuel one call of the module spends, its charge included.
fn spent(wat: &str) -> u64 {
    let (api, content) = (api(), set(wat));
    let mut host = ModHost::new(&api, &content);
    let view = ModView::new(&api);
    host.call(
        &api,
        &mut TickCtx::new(1, 0).with_content(content),
        "on_tick",
        &[],
        &view,
    );
    assert_eq!(host.fault(0), None);
    host.fuel(0).unwrap().1
}

#[test]
fn exports_and_types_are_capped() {
    assert_eq!(verdict(&module(256, 1)), Ok(()));
    assert_eq!(verdict(&module(1, 1024)), Ok(()));
    for (wat, what) in [
        (module(257, 1), "257 exports"),
        (module(1, 1025), "1025 types"),
    ] {
        let refused = verdict(&wat).expect_err("refused");
        assert_eq!(refused.kind, FaultKind::Invalid);
        assert!(refused.reason.contains(what), "{}", refused.reason);
    }
}

#[test]
fn exports_and_types_past_sixteen_are_charged() {
    let base = spent(&module(1, 1));
    assert_eq!(spent(&module(16, 16)), base, "the base pays for 16 of each");
    assert_eq!(spent(&module(17, 16)), base + 8);
    assert_eq!(spent(&module(16, 17)), base + 8);
    assert_eq!(spent(&module(256, 1024)), base + 8 * (240 + 1008));
}
