//! `cargo run -p star_vault` plays Star Vault in a desktop window.
#![forbid(unsafe_code)]

#[cfg(feature = "desktop")]
fn main() -> anyhow::Result<()> {
    linterna::play::<star_vault::StarVault>(star_vault::Config::default()).run()
}

#[cfg(not(feature = "desktop"))]
fn main() {
    println!("This build has no window. Build it with the `desktop` feature.");
}
