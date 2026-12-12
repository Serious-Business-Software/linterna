//! `cargo run -p teatime` plays the scene in a window. Walk with A and D or the arrows; Enter, Space, J or Shift moves
//! the dialogue on and picks up the tin; F3 shows the frame times. Sound captions are on.

#[cfg(feature = "window")]
fn main() -> anyhow::Result<()> {
    linterna::play::<teatime::Teatime>(teatime::TeatimeConfig::default())
        .sounds(teatime::sounds::sounds())
        .captions(true)
        .run()
}

#[cfg(not(feature = "window"))]
fn main() {
    eprintln!("built without the window feature; run the tests instead");
}
