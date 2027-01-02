//! Run with cargo run -p game --release --example focus_cost.
//! Median nanoseconds per 256 ticks across nine samples.
use game::{Inputs, Ui};
use std::{hint::black_box, time::Instant};

fn measure(label: &str, size: u32, focus: u32, navigate: bool) {
    let order: Vec<_> = (0..size).collect();
    let idle = Inputs::default();
    let mut next = Inputs::default();
    next.players[0].axis[1] = -1;
    let mut ui = Ui::default();
    ui.tick(&idle, &idle, &[focus]);
    let mut samples = [0; 9];
    for sample in &mut samples {
        let start = Instant::now();
        for _ in 0..256 {
            let input = if navigate { &next } else { &idle };
            ui.tick(black_box(input), black_box(&idle), black_box(&order));
            black_box(&ui);
        }
        *sample = start.elapsed().as_nanos();
    }
    samples.sort_unstable();
    println!("{label} {} ns", samples[4]);
}

fn main() {
    measure("first16", 16, 0, false);
    measure("late16", 16, 14, false);
    measure("late256", 256, 252, false);
    measure("late4096", 4096, 4000, false);
    measure("move256", 256, 0, true);
}
