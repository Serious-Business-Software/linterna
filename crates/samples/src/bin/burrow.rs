//! Click the window to look around, walk with WASD, dig with Space, and jump with the second button.

#[cfg(all(feature = "window", feature = "d3"))]
fn main() -> anyhow::Result<()> {
    linterna::play::<samples::burrow::Burrow>(samples::burrow::BurrowConfig::default()).run()
}

#[cfg(not(all(feature = "window", feature = "d3")))]
fn main() {
    eprintln!("built without window+d3 features; run with `--features d3`");
}
