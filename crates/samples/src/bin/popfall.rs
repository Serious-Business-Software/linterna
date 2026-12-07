//! Aim with A and D or the left stick, fire with J, Shift or South. Join three of a colour to pop them; after
//! the ceiling comes down, press Action to start again.

fn main() -> anyhow::Result<()> {
    use samples::popfall::{Popfall, PopfallConfig};
    linterna::run::<Popfall>(PopfallConfig::default(), 1)
}
