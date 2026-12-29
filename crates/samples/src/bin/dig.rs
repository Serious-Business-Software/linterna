//! Click the window to look around, fly with WASD, and dig with Space.

#[cfg(all(feature = "window", feature = "d3"))]
fn main() -> anyhow::Result<()> {
    linterna::play::<samples::dig::Dig>(samples::dig::DigConfig::default()).run()
}

#[cfg(not(all(feature = "window", feature = "d3")))]
fn main() {
    eprintln!("built without window+d3 features; run with `--features d3`");
}
