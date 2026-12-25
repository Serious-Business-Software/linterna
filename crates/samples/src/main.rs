//! The phone sample: tilt, shake, five fingers and every haptic, with the raw sensor numbers on the screen. A phone app
//! is the binary named like its package, so this is what `cargo xtask ios samples` puts on a phone.

#![forbid(unsafe_code)]

#[cfg(feature = "window")]
fn main() -> anyhow::Result<()> {
    samples::play()
}

#[cfg(not(feature = "window"))]
fn main() {
    eprintln!("built without the window feature; run the tests instead");
}
