//! Run with A and D or the left stick, jump with J, Shift or South. Collect the three coins.

fn main() -> anyhow::Result<()> {
    use samples::platformer::{Platformer, PlatformerConfig};
    linterna::run::<Platformer>(PlatformerConfig::default(), 1)
}
