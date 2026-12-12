//! `cargo run -p teatime --bin teatime-tour -- <path>` writes the scripted playthrough's replay (`teatime::tour`) as
//! JSON, for `cargo xtask clip teatime <path> --to <tick>`. The repository keeps it in `replays/tour.json`.

fn main() -> anyhow::Result<()> {
    let path = std::env::args()
        .nth(1)
        .ok_or_else(|| anyhow::anyhow!("usage: teatime-tour <replay.json>"))?;
    let replay = teatime::tour::replay();
    std::fs::write(&path, serde_json::to_string(&replay)? + "\n")?;
    println!("wrote {} ticks to {path}", replay.inputs.len());
    Ok(())
}
