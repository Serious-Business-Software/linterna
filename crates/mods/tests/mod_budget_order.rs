//! MD-16 (security review, finding 2): fuel budgets must nest, so a mod that never stops faults on its own call
//! budget instead of spending the shared budget every tick, and a mod the shared budget skips is announced with a
//! `mod_skipped` event (mods and runtime content contract, rule 22).

use content::{ContentSet, Limits, Pack};
use game::TickCtx;
use mods::{FaultKind, ModApi, ModHost, ModLimits, ModView};

const FOREVER: &str = r#"(module (func (export "on_tick") (loop $l (br $l))))"#;
const IDLE: &str = r#"(module (func (export "on_tick")))"#;

fn api(limits: ModLimits) -> ModApi {
    ModApi::new(1)
        .hook("on_tick", &[], false, "")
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

#[test]
#[should_panic(expected = "mod fuel must nest")]
fn a_call_budget_above_the_tick_budget_panics() {
    api(ModLimits {
        fuel_per_call: 30_000,
        fuel_per_tick: 20_000,
        ..ModLimits::DEFAULT
    });
}

#[test]
#[should_panic(expected = "mod fuel must nest")]
fn a_tick_budget_above_the_shared_budget_panics() {
    api(ModLimits {
        fuel_per_tick: 30_000,
        fuel_per_tick_total: 20_000,
        ..ModLimits::DEFAULT
    });
}

#[test]
fn a_mod_that_never_stops_faults_and_skips_are_announced() {
    let limits = ModLimits {
        fuel_per_call: 20_000,
        fuel_per_tick: 20_000,
        fuel_per_tick_total: 20_000,
        ..ModLimits::DEFAULT
    };
    let (api, content) = (api(limits), set(&[FOREVER, IDLE]));
    let mut host = ModHost::new(&api, &content);
    let view = ModView::new(&api);
    let mut ctx = TickCtx::new(1, 0).with_content(content.clone());
    let out = host.call(&api, &mut ctx, "on_tick", &[], &view);
    assert_eq!((out.faulted, out.skipped), (vec![0], vec![1]));
    assert_eq!(host.fault(0).map(|f| f.kind), Some(FaultKind::OutOfFuel));
    let kinds: Vec<_> = ctx.events().iter().map(|e| (e.kind, e.id)).collect();
    assert_eq!(kinds, [("mod_fault", 0), ("mod_skipped", 1)]);
    let mut ctx = TickCtx::new(1, 1).with_content(content);
    let out = host.call(&api, &mut ctx, "on_tick", &[], &view);
    assert!(
        out.faulted.is_empty() && out.skipped.is_empty(),
        "the faulted mod no longer starves the idle one"
    );
    assert!(ctx.events().is_empty());
}

#[test]
fn a_mod_the_shared_fuel_cannot_fully_pay_for_never_runs() {
    let limits = ModLimits {
        fuel_per_call: 20_000,
        fuel_per_tick: 20_000,
        fuel_per_tick_total: 21_000,
        ..ModLimits::DEFAULT
    };
    let (api, content) = (api(limits), set(&[IDLE, FOREVER, IDLE]));
    let mut host = ModHost::new(&api, &content);
    let view = ModView::new(&api);
    for t in 0..3 {
        let mut ctx = TickCtx::new(1, t).with_content(content.clone());
        let out = host.call(&api, &mut ctx, "on_tick", &[], &view);
        // The idle mod leaves less than a whole call, so the endless mod is skipped before it spends anything.
        assert_eq!((out.faulted, out.skipped), (vec![], vec![1, 2]));
        assert_eq!(host.fuel(1), Some((t, 0)));
    }
}
