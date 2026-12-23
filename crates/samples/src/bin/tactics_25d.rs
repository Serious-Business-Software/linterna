//! Move cursor with mouse or WASD; press Space, J, or Left Click to select, move, or strike.

#[cfg(all(feature = "window", feature = "d3"))]
fn main() -> anyhow::Result<()> {
    linterna::play::<samples::tactics_25d::Tactics25d>(
        samples::tactics_25d::Tactics25dConfig::default(),
    )
    .run()
}

#[cfg(not(all(feature = "window", feature = "d3")))]
fn main() {
    eprintln!("built without window+d3 features; run with `--features d3`");
}
