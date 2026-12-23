//! Click the window to lock look, move with WASD, and fire bolts with Space or Left Click.

#[cfg(all(feature = "window", feature = "d3"))]
fn main() -> anyhow::Result<()> {
    linterna::play::<samples::arena_3d::Arena3d>(samples::arena_3d::Arena3dConfig::default()).run()
}

#[cfg(not(all(feature = "window", feature = "d3")))]
fn main() {
    eprintln!("built without window+d3 features; run with `--features d3`");
}
