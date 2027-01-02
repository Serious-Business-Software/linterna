//! `cargo run -p pocket_coin` opens Pocket Coin in a desktop window.

#![forbid(unsafe_code)]

#[cfg(feature = "desktop")]
fn main() -> anyhow::Result<()> {
    linterna::play::<pocket_coin::PocketCoin>(pocket_coin::Config::default())
        .saves()
        .run()
}

#[cfg(not(feature = "desktop"))]
fn main() {
    println!("This build has no window. Build it with the `desktop` feature.");
}
