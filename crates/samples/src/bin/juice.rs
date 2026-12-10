//! Juice lab: punch the three sparring bots with Space or J, and switch the effects on one at a time with keys 1 to
//! 7 (0 for all) to feel what each adds. Enter starts a new round; R replays the last one from its recording and
//! shows whether it reached the same hash. While it runs, edit `crates/samples/shaders/juice_flash.wgsl` to change
//! the hit flash.

#[cfg(feature = "window")]
fn main() -> anyhow::Result<()> {
    let bindings = linterna::bindings::ActionMap::from_json(samples::juice::BINDINGS)?;
    linterna::play::<samples::juice::JuiceLab>(samples::juice::Effects::default())
        .bindings(bindings)
        .shader_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/shaders"))
        .run()
}

#[cfg(not(feature = "window"))]
fn main() {
    eprintln!("built without the window feature; run the tests instead");
}
