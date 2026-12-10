//! Knockabout: a 2.5D arena brawler. Pick one of four brawlers and fight the CPU or a friend, best of three.
//! Player one moves with WASD, jabs with F or Space and throws a heavy with G; player two uses the arrows, K and L.
//! Enter confirms, Backspace goes back, R replays the last round after a match, and keys 1 to 7 (0 for all) switch
//! Juice lab's effects. Gamepads work too: South jabs and West throws a heavy.

#[cfg(feature = "window")]
fn main() -> anyhow::Result<()> {
    let bindings = linterna::bindings::ActionMap::from_json(samples::brawl::BINDINGS)?;
    linterna::play::<samples::brawl::Knockabout>(samples::brawl::DEFAULT)
        .bindings(bindings)
        .sounds(samples::brawl::sounds::sounds())
        .shader_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/shaders"))
        .run()
}

#[cfg(not(feature = "window"))]
fn main() {
    eprintln!("built without the window feature; run the tests instead");
}
