//! Move with WASD or the left stick. Survive the chasers; press J, Shift or South to start again.

#[cfg(feature = "window")]
fn main() -> anyhow::Result<()> {
    linterna::run::<samples::dodge::Dodge>(samples::dodge::DodgeConfig::default(), 1)
}

#[cfg(not(feature = "window"))]
fn main() {
    eprintln!("built without the window feature; run the tests instead");
}
