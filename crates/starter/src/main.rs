//! `cargo run -p starter` plays the game. Edit `starter.json` while it runs to tune it.

#![forbid(unsafe_code)]

#[cfg(feature = "window")]
fn main() -> anyhow::Result<()> {
    let config = starter::Config::default();
    linterna::play::<starter::Starter>(config)
        .config_file(concat!(env!("CARGO_MANIFEST_DIR"), "/starter.json"))
        .saves()
        .run()
}

#[cfg(not(feature = "window"))]
fn main() {
    eprintln!("built without the window feature; run the tests instead");
}
