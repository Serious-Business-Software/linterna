//! A portrait game: tap Play, tap the big button to score, and Pause (top right) for settings. Opens a tall window
//! on the desktop; on a phone it fills the screen above the home indicator.

#[cfg(feature = "window")]
fn main() -> anyhow::Result<()> {
    linterna::play::<samples::portrait::Portrait>(samples::portrait::PortraitConfig::default())
        .run()
}

#[cfg(not(feature = "window"))]
fn main() {
    eprintln!("built without the window feature; run the tests instead");
}
