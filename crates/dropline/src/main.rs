//! `cargo run -p dropline` plays Drop Line in a window. The mouse wheel, or `[` and `]`, turn the crank; A and D or the
//! arrows steer; Enter, Space or J starts.

#![forbid(unsafe_code)]

#[cfg(feature = "desktop")]
fn main() -> anyhow::Result<()> {
    let start = linterna::Sounds::new(include_str!("../audio.json"));
    let sounds = dropline::SOUND_FILES
        .iter()
        .fold(start, |sounds, (path, bytes)| {
            let name = path.trim_start_matches("assets/").trim_end_matches(".wav");
            sounds.file(name, bytes)
        });
    linterna::play::<dropline::DropLine>(dropline::Config::default())
        .sounds(sounds)
        .saves()
        .run()
}

#[cfg(not(feature = "desktop"))]
fn main() {
    println!("This build has no window. Build it with the `desktop` feature.");
}
