//! Pick a unit with the buttons at the bottom (mouse, touch, or WASD and Space), then act from the menu beside it.
//! Backspace goes back. The UI is drawn with the default theme.

#[cfg(feature = "window")]
fn main() -> anyhow::Result<()> {
    linterna::play::<samples::tactics::Tactics>(samples::tactics::TacticsConfig::default()).run()
}

#[cfg(not(feature = "window"))]
fn main() {
    eprintln!("built without the window feature; run the tests instead");
}
