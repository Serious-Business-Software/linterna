//! Runs the headless video bench on the committed test clip and prints its counts, peak bytes and wall times.
//!
//! ```text
//! cargo run -p video --example bench
//! ```

use std::path::Path;

use video::bench;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../samples/videos/intro.ogv");
    let clip = std::fs::read(&path)?;
    let report = bench::run(&clip)?;
    println!("counts: {:?}", report.counts);
    for (name, time) in &report.sections {
        println!("{name}: {:.3} ms", time.as_secs_f64() * 1000.0);
    }
    Ok(())
}
