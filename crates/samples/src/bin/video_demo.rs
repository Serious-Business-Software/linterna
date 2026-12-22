//! Watch the intro, or press Enter or South's Start to skip it, then watch it loop on a television. J, Space or South
//! starts the loop again.

#[cfg(feature = "window")]
fn main() -> anyhow::Result<()> {
    use samples::video_demo::{VideoDemo, VideoDemoConfig};
    linterna::play::<VideoDemo>(VideoDemoConfig::default())
        .video_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/videos"))
        .captions(true)
        .run()
}

#[cfg(not(feature = "window"))]
fn main() {
    eprintln!("built without the window feature; run the tests instead");
}
