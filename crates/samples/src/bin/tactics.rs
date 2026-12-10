//! Pick a unit with the buttons at the bottom (mouse, touch, or WASD and Space), then act from the menu beside it.
//! Backspace goes back. The UI is drawn with the default theme.

fn main() -> anyhow::Result<()> {
    linterna::play::<samples::tactics::Tactics>(samples::tactics::TacticsConfig::default()).run()
}
