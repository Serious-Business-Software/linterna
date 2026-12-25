//! Run with A and D or the left stick, jump with J, Shift or South. Collect the three coins. In a debug build F7 opens
//! the jump tool, which tunes the running game and writes `crates/samples/platformer.json`.

#[cfg(feature = "window")]
fn main() -> anyhow::Result<()> {
    samples::platformer::play().run()
}

#[cfg(not(feature = "window"))]
fn main() {
    eprintln!("built without the window feature; run the tests instead");
}
