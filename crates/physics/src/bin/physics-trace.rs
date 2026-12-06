//! Print tick, hash, sensor edges, and checkpoint hex for the shared physics trace.

#[cfg(not(target_arch = "wasm32"))]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use physics::SensorEdge;
    use physics::trace::{native_script_trace, restore_script_trace};
    use std::io::{self, Write};

    let args: Vec<_> = std::env::args().skip(1).collect();
    let samples = match args.as_slice() {
        [] => native_script_trace()?,
        [checkpoint] => restore_script_trace(&decode_hex(checkpoint)?)?,
        _ => return Err("usage: physics-trace [checkpoint-hex]".into()),
    };
    let mut out = io::BufWriter::new(io::stdout().lock());
    for sample in samples {
        write!(out, "{} {} ", sample.tick, sample.hash.to_hex())?;
        if sample.sensors.is_empty() {
            write!(out, "-")?;
        }
        for (index, event) in sample.sensors.iter().enumerate() {
            if index != 0 {
                write!(out, ",")?;
            }
            let edge = match event.edge {
                SensorEdge::Enter => "enter",
                SensorEdge::Exit => "exit",
            };
            write!(out, "{}/{}/{}", event.pair[0].0, event.pair[1].0, edge)?;
        }
        write!(out, " ")?;
        for byte in sample.checkpoint {
            write!(out, "{byte:02x}")?;
        }
        writeln!(out)?;
    }
    out.flush()?;
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
fn decode_hex(text: &str) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    if !text.is_ascii() || !text.len().is_multiple_of(2) {
        return Err("checkpoint must be even-length hexadecimal".into());
    }
    (0..text.len())
        .step_by(2)
        .map(|i| Ok(u8::from_str_radix(&text[i..i + 2], 16)?))
        .collect()
}

#[cfg(target_arch = "wasm32")]
fn main() {
    // The wasm target uses physics::trace::wasm_trace_entry through a future headless host.
}
