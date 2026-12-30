//! Turn with the mouse or the arrows, and shoot the slimes to split them.

#[cfg(all(feature = "window", feature = "d3"))]
fn main() -> anyhow::Result<()> {
    linterna::play::<samples::slime::Slimes>(()).run()
}

#[cfg(not(all(feature = "window", feature = "d3")))]
fn main() {
    eprintln!("built without window+d3 features; run with `--features d3`");
}
