//! A garden with a shop. A debug build sells through the pretend store, which takes no money and asks how each
//! purchase should end; Manage subscription undoes them.

#[cfg(feature = "window")]
fn main() -> anyhow::Result<()> {
    use samples::garden::{Garden, GardenConfig};
    linterna::play::<Garden>(GardenConfig::default())
        .store(linterna::store::on_device::<Garden>())
        .run()
}

#[cfg(not(feature = "window"))]
fn main() {
    eprintln!("built without the window feature; run the tests instead");
}
