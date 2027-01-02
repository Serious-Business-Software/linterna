//! `cargo run -p emerald_run` plays Emerald Run in a desktop window.

#![forbid(unsafe_code)]

#[cfg(feature = "desktop")]
fn main() -> anyhow::Result<()> {
    linterna::play::<emerald_run::EmeraldRun>(emerald_run::Config::default())
        .saves()
        .run()
}

#[cfg(not(feature = "desktop"))]
fn main() {
    println!("Built without the `desktop` feature; run tests or build with `--features desktop`.");
}
