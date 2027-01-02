use build_nes::emu::bus::{Bus, DirtyPattern, FlatBus};
use build_nes::emu::cpu::{Cpu, CpuState};
use std::collections::BTreeSet;

const VECTORS: &str = include_str!("nes6502_reference.csv");

fn hex8(s: &str) -> u8 {
    u8::from_str_radix(s, 16).expect("valid hex byte")
}

fn hex16(s: &str) -> u16 {
    u16::from_str_radix(s, 16).expect("valid hex word")
}

#[test]
fn ricoh_2a03_matches_external_reference_vectors() {
    let mut count = 0usize;
    let mut opcodes = BTreeSet::new();
    for raw in VECTORS.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let cols: Vec<&str> = line.split(',').collect();
        assert_eq!(cols.len(), 17, "bad vector row: {line}");
        let name = cols[0];
        let mut bus = FlatBus::new(DirtyPattern::All55);
        let init = CpuState {
            pc: hex16(cols[1]),
            sp: hex8(cols[2]),
            a: hex8(cols[3]),
            x: hex8(cols[4]),
            y: hex8(cols[5]),
            p: hex8(cols[6]),
        };
        let bytes = cols[7];
        assert_eq!(bytes.len() % 2, 0);
        for (i, chunk) in bytes.as_bytes().chunks_exact(2).enumerate() {
            let s = std::str::from_utf8(chunk).expect("ascii hex");
            let byte = hex8(s);
            if i == 0 {
                opcodes.insert(byte);
            }
            bus.write(init.pc.wrapping_add(i as u16), byte);
        }
        if !cols[8].is_empty() {
            for pair in cols[8].split(';') {
                let (a, v) = pair.split_once(':').expect("addr:val");
                bus.write(hex16(a), hex8(v));
            }
        }
        let mut cpu = Cpu::new();
        cpu.load_state(init);
        let got_cycles = cpu.step(&mut bus);
        assert!(!cpu.jammed, "{name}: CPU jammed");

        let want = CpuState {
            pc: hex16(cols[9]),
            sp: hex8(cols[10]),
            a: hex8(cols[11]),
            x: hex8(cols[12]),
            y: hex8(cols[13]),
            p: hex8(cols[14]),
        };
        let want_cycles: u8 = cols[15].parse().expect("cycles");
        assert_eq!(cpu.state(), want, "{name}: state mismatch");
        assert_eq!(got_cycles, want_cycles, "{name}: cycle count mismatch");

        if !cols[16].is_empty() {
            for pair in cols[16].split(';') {
                let (a, v) = pair.split_once(':').expect("addr:val");
                assert_eq!(bus.read(hex16(a)), hex8(v), "{name}: mem ${a} mismatch");
            }
        }
        count += 1;
    }
    assert_eq!(
        opcodes.len(),
        151,
        "reference vectors must cover all 151 official Ricoh 2A03 opcodes"
    );
    assert!(
        count >= 180,
        "expected at least 180 reference vectors, got {count}"
    );
}

#[test]
fn delay_loop_takes_documented_1276_cycles() {
    // LDX #$FF (2) + 255 * DEX (2) + 254 * BNE taken same page (3) + 1 * BNE not taken (2) = 1276
    let mut bus = FlatBus::new(DirtyPattern::AllFf);
    bus.write(0x8000, 0xA2);
    bus.write(0x8001, 0xFF);
    bus.write(0x8002, 0xCA); // DEX
    bus.write(0x8003, 0xD0); // BNE $8002 (-3 = 0xFD)
    bus.write(0x8004, 0xFD);
    bus.write(0xFFFC, 0x00);
    bus.write(0xFFFD, 0x80);

    let mut cpu = Cpu::new();
    cpu.reset(&mut bus);
    let start_cycles = cpu.cycles;
    let mut steps = 0u32;
    while cpu.pc != 0x8005 && steps < 1000 {
        cpu.step(&mut bus);
        steps += 1;
    }
    assert_eq!(cpu.pc, 0x8005);
    assert_eq!(cpu.x, 0);
    assert_eq!(cpu.cycles - start_cycles, 1276);
}
