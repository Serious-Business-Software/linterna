//! The cross-platform runner (F-48): prints a scenario's single-threaded state hashes, one per line. The gate builds
//! it outside any workspace against a candidate's `sim`, so the same source runs on Linux and on macOS.
#![forbid(unsafe_code)]

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let ticks: u32 = args[2].parse().expect("ticks is a number");
    let text = std::fs::read_to_string(&args[1]).expect("the scenario is readable");
    let scenario = sim::load_scenario(&text).expect("the scenario parses");
    let resolved = scenario.validate().expect("the scenario is valid");
    let mut cpu = sim::CpuSim::new(&resolved, sim::Threads::Single);
    for hash in sim::run(&mut cpu, &scenario, ticks) {
        println!("{}", hash.to_hex());
    }
}
