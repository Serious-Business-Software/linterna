//! `cargo run -p dropline --bin dropline-tour -- <folder>` writes the tour's replay as `tour.json` and pictures of it as
//! a handheld shows them. The repository keeps the replay in `replays/tour.json`.

#[cfg(feature = "desktop")]
fn main() -> anyhow::Result<()> {
    use dropline::{DropLine, tour};
    use linterna::one_bit;
    use std::path::PathBuf;

    let folder = std::env::args().nth(1);
    let folder = folder.ok_or_else(|| anyhow::anyhow!("usage: dropline-tour <folder>"))?;
    let folder = PathBuf::from(folder);
    std::fs::create_dir_all(&folder)?;
    let replay = tour::session().record();
    let text = serde_json::to_string(&replay)? + "\n";
    std::fs::write(folder.join("tour.json"), text)?;
    let mut session = handheld::prelude::Session::<DropLine>::from_replay(&replay, 30)?;
    for (tick, inputs) in replay.inputs.iter().enumerate() {
        session.step(inputs);
        if tick % 60 == 30 {
            one_bit::save_png(&session, &folder.join(format!("{tick:04}.png")))?;
        }
    }
    println!(
        "{} ticks, {} points",
        replay.inputs.len(),
        session.state().score
    );
    Ok(())
}

#[cfg(not(feature = "desktop"))]
fn main() {
    println!("This build draws no pictures. Build it with the `desktop` feature.");
}
