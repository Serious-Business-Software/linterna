//! `cargo run -p astro_disc` plays Astro Disc in a desktop window; `--no-default-features` builds pure `#![no_std]`.
#![forbid(unsafe_code)]

#[cfg(feature = "desktop")]
fn main() -> anyhow::Result<()> {
    linterna::play::<astro_disc::AstroDisc>(astro_disc::Config::default()).run()
}

#[cfg(not(feature = "desktop"))]
fn main() {}
