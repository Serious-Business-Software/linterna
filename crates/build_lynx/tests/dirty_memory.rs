use build_lynx::emu::memory::{BusRegion, DirtyPattern, Memory};

#[test]
fn dirty_memory_patterns_initialize_all_64kb() {
    let ff = Memory::new(DirtyPattern::AllFf);
    assert!(ff.dram().iter().all(|&b| b == 0xFF));

    let alt = Memory::new(DirtyPattern::All55);
    assert!(alt.dram().iter().all(|&b| b == 0x55));

    let seeded_a = Memory::new(DirtyPattern::Seeded(0));
    let seeded_b = Memory::new(DirtyPattern::Seeded(0));
    let seeded_c = Memory::new(DirtyPattern::Seeded(42));
    assert_eq!(seeded_a.dram(), seeded_b.dram());
    assert_ne!(seeded_a.dram(), seeded_c.dram());
    let nonzero = seeded_a.dram().iter().filter(|&&b| b != 0).count();
    assert!(nonzero > 60_000, "seeded RAM should not be mostly zero");
}

#[test]
fn mapctl_switches_overlays_while_suzy_and_dma_bypass_to_dram() {
    let mut mem = Memory::new(DirtyPattern::AllFf);
    assert_eq!(mem.mapctl(), 0x00);
    assert_eq!(mem.classify_cpu_addr(0xFC00), BusRegion::Suzy);
    assert_eq!(mem.classify_cpu_addr(0xFD00), BusRegion::Mikey);
    assert_eq!(mem.classify_cpu_addr(0xFE00), BusRegion::Rom);
    assert_eq!(mem.classify_cpu_addr(0xFFF9), BusRegion::MapCtl);
    assert_eq!(mem.classify_cpu_addr(0xFFFE), BusRegion::Vectors);

    // Suzy/DMA writes physical DRAM under the I/O window (Framebuffer 1 at $E000-$FFDF).
    mem.write_dram(0xFC10, 0xA5);
    assert_eq!(mem.read_dram(0xFC10), 0xA5);
    // CPU still sees Suzy at $FC10 until MAPCTL bit 0 is set.
    assert_eq!(mem.cpu_read_dram_or_mapctl(0xFC10), None);
    assert!(!mem.cpu_write_dram_or_mapctl(0xFC10, 0x33));
    assert_eq!(mem.read_dram(0xFC10), 0xA5);

    // Disable Suzy, Mikey, ROM, and Vectors overlays via $FFF9.
    assert!(mem.cpu_write_dram_or_mapctl(0xFFF9, 0x0F));
    assert_eq!(mem.cpu_read_dram_or_mapctl(0xFFF9), Some(0x0F));
    assert_eq!(mem.classify_cpu_addr(0xFC10), BusRegion::Dram);
    assert_eq!(mem.classify_cpu_addr(0xFD20), BusRegion::Dram);
    assert_eq!(mem.classify_cpu_addr(0xFE00), BusRegion::Dram);
    assert_eq!(mem.classify_cpu_addr(0xFFFE), BusRegion::Dram);
    assert_eq!(mem.cpu_read_dram_or_mapctl(0xFC10), Some(0xA5));

    // Bit 7 disables sequential DRAM mode.
    assert!(mem.sequential_enabled());
    assert!(mem.cpu_write_dram_or_mapctl(0xFFF9, 0x8F));
    assert!(!mem.sequential_enabled());
}
