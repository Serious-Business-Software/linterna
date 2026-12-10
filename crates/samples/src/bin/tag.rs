//! Player one moves with WASD, player two with the arrow keys; whoever is red is it. While it runs, edit and save
//! `crates/samples/shaders/flash.wgsl` to see the hit flash change without a restart.

fn main() -> anyhow::Result<()> {
    linterna::play::<samples::tag::Tag>(samples::tag::TagConfig::default())
        .shader_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/shaders"))
        .run()
}
