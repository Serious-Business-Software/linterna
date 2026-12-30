//! Hold D or the right arrow to wind the gate up, and let go to let it down.

#[cfg(all(feature = "window", feature = "d3"))]
fn main() -> anyhow::Result<()> {
    linterna::play::<samples::gatehouse::Gatehouse>(()).run()
}

#[cfg(not(all(feature = "window", feature = "d3")))]
fn main() {
    eprintln!("built without window+d3 features; run with `--features d3`");
}
