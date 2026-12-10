//! Run with A and D or the left stick, jump with J, Shift or South. Collect the three coins.

#[cfg(feature = "window")]
fn main() -> anyhow::Result<()> {
    use samples::platformer::{Platformer, PlatformerConfig};
    linterna::run::<Platformer>(PlatformerConfig::default(), 1)
}

#[cfg(not(feature = "window"))]
fn main() {
    eprintln!("built without the window feature; run the tests instead");
}
