//! Aim with A and D or the left stick, fire with J, Shift or South. Join three of a colour to pop them; after
//! the ceiling comes down, press Action to start again.

#[cfg(feature = "window")]
fn main() -> anyhow::Result<()> {
    use samples::popfall::{Popfall, PopfallConfig};
    linterna::run::<Popfall>(PopfallConfig::default(), 1)
}

#[cfg(not(feature = "window"))]
fn main() {
    eprintln!("built without the window feature; run the tests instead");
}
