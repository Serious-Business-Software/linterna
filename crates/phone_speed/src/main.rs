//! Plays the phone speed test (`docs/speed-test.md`).

#![forbid(unsafe_code)]

#[cfg(feature = "window")]
fn main() -> anyhow::Result<()> {
    phone_speed::play()
}

#[cfg(not(feature = "window"))]
fn main() {
    eprintln!("built without the window feature; run the tests instead");
}
