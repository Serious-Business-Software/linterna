//! Move with WASD or the left stick. Survive the chasers; press J, Shift or South to start again.

fn main() -> anyhow::Result<()> {
    linterna::run::<samples::dodge::Dodge>(samples::dodge::DodgeConfig::default(), 1)
}
