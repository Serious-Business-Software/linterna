//! Conformance test 37 of the render contract: the headless frame benchmark. Plan resolution of the largest plan the
//! limits allow, and each post pass at 1920 by 1080, are timed and reported. The timings are Local (this Mac's GPU),
//! so they run only when `LINTERNA_LOCAL_TESTS` is set, and they only report until the budgets are frozen. The plan
//! the benchmark resolves is checked everywhere.

use render::bench::{LOCAL_ENV, cases, local, maximum_plan, pass_timings, plan_resolution_ms};
use render::plan::{BackendKind, DeviceCaps, Pass, resolve};

#[test]
fn the_benchmark_plan_sits_at_every_limit() {
    let caps = DeviceCaps {
        max_texture_side: 16384,
        float_render: true,
        backend: BackendKind::Metal,
    };
    let plan = maximum_plan();
    let (resolved, warnings) = resolve(&plan, [1920, 1080], &caps, game::render::Quality::Full);
    assert!(warnings.is_empty(), "{warnings:?}");
    let count = |f: fn(&Pass) -> bool| resolved.passes().iter().filter(|p| f(p)).count();
    assert_eq!(count(|p| matches!(p, Pass::Camera { .. })), 4);
    assert_eq!(count(|p| matches!(p, Pass::Target { .. })), 8);
    // 4 per camera, 4 per target, 8 in each main stage.
    assert_eq!(count(|p| matches!(p, Pass::Post { .. })), 16 + 32 + 16);
    let names: Vec<&str> = cases().iter().map(|c| c.0).collect();
    for name in [
        "scene",
        "vignette",
        "pixelate",
        "chromatic",
        "grade",
        "crt",
        "bloom",
        "retro",
    ] {
        assert!(names.contains(&name), "{name} in {names:?}");
    }
    assert_eq!(LOCAL_ENV, "LINTERNA_LOCAL_TESTS");
}

#[test]
fn frame_budget_benchmark() {
    if !local() {
        eprintln!("frame_budget_benchmark: Local, skipped (set {LOCAL_ENV}=1 on this Mac)");
        return;
    }
    let start = std::time::Instant::now();
    let now = move || start.elapsed().as_secs_f64() * 1000.0;
    let resolve_ms = plan_resolution_ms(2000, &now);
    println!("plan resolution (maximum plan): {resolve_ms:.4} ms");
    let gpu = render::gpu::Gpu::new_headless().expect("gpu");
    println!("adapter: {}", gpu.adapter_summary());
    for t in pass_timings(&gpu, [1920, 1080], 120, &now) {
        println!(
            "{:<10} frame {:>8.3} ms  pass {:>8.3} ms",
            t.name, t.frame_ms, t.pass_ms
        );
    }
}
