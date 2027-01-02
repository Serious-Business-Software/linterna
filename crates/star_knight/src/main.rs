//! `cargo run -p star_knight` plays Star Knight in a desktop window.
//! Arrow keys or WASD steer; Space/J/Enter fires (`ACTION`); K/Shift triggers Nova Shield (`SECONDARY`).
#![forbid(unsafe_code)]

#[cfg(feature = "desktop")]
fn main() -> anyhow::Result<()> {
    linterna::play::<star_knight::StarKnight>(star_knight::Config::default())
        .saves()
        .run()
}

#[cfg(not(feature = "desktop"))]
fn main() {}
