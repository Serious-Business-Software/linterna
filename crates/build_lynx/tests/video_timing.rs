//! Mikey LCD Display DMA, RGB444 palette, and video-timing fault verification (`video-timing`).

use build_lynx::emu::display::{DMA_TICKS_PER_LINE, Display, SCREEN_H, SCREEN_W};
use build_lynx::emu::memory::{DirtyPattern, Memory};

#[test]
fn active_display_front_buffer_writes_are_flagged_while_back_buffer_is_clean() {
    let mut disp = Display::new();
    // Front buffer is $C000-$DFDF; back buffer is $E000-$FFDF.
    assert_eq!(disp.active_front_buffer, 0xC000);

    // Writing to the active front buffer during active scanlines (in_vblank = false) is a fault.
    assert!(disp.check_dram_write(0xC000, false));
    assert!(disp.check_dram_write(0xDFDF, false));
    assert_eq!(disp.report.front_buffer_tear_writes, 2);

    // Writing to the back buffer during active display is safe (double buffering).
    assert!(!disp.check_dram_write(0xE000, false));
    assert!(!disp.check_dram_write(0xFFDF, false));
    assert_eq!(disp.report.front_buffer_tear_writes, 2);

    // Writing to the front buffer during VBlank is also safe.
    assert!(!disp.check_dram_write(0xC000, true));
    assert_eq!(disp.report.front_buffer_tear_writes, 2);

    // Mid-frame DISPADR / palette writes are tracked separately from hardware tearing faults.
    assert!(disp.write_reg(0xFD94, 0x00, false));
    assert!(disp.write_reg(0xFD95, 0xE0, false));
    assert!(disp.write_reg(0xFDA1, 0x0F, false));
    assert_eq!(disp.report.mid_frame_dispadr_writes, 2);
    assert_eq!(disp.report.mid_frame_palette_writes, 1);
    // DISPADR does not flip until VBlank end!
    assert_eq!(disp.active_front_buffer, 0xC000);
    disp.latch_vblank_end();
    assert_eq!(disp.active_front_buffer, 0xE000);
}

#[test]
fn display_dma_reads_framebuffer_under_io_and_expands_rgb444_palette() {
    let mut mem = Memory::new(DirtyPattern::AllFf);
    // MAPCTL = 0x00 (I/O & ROM mapped for CPU), yet Display DMA reads physical DRAM at $E000-$FFDF.
    assert!(mem.suzy_mapped() && mem.mikey_mapped() && mem.rom_mapped());

    let mut disp = Display::new();
    // Flip to Framebuffer 1 ($E000) during VBlank and set palette entry 1 = bright red (R=15,G=0,B=0)
    // and entry 2 = bright green (R=0,G=15,B=0).
    assert!(disp.write_reg(0xFD94, 0x00, true));
    assert!(disp.write_reg(0xFD95, 0xE0, true));
    assert!(disp.write_reg(0xFDA1, 0x00, true));
    assert!(disp.write_reg(0xFDB1, 0x0F, true)); // R=15, B=0
    assert!(disp.write_reg(0xFDA2, 0x0F, true)); // G=15
    assert!(disp.write_reg(0xFDB2, 0x00, true));
    disp.latch_vblank_end();
    assert_eq!(disp.report.mid_frame_dispadr_writes, 0);
    assert_eq!(disp.report.mid_frame_palette_writes, 0);

    // Write pixel pair (1, 2) at line 0, col 0 ($E000) and under the I/O region ($FC00 = line 89, col 40).
    mem.write_dram(0xE000, 0x12);
    mem.write_dram(0xFC00, 0x21);

    let mut total_dma = 0;
    for line in 0..SCREEN_H {
        total_dma += disp.render_scanline(line, &mem);
    }
    assert_eq!(total_dma, (SCREEN_H as u64) * DMA_TICKS_PER_LINE);
    assert_eq!(total_dma, 34_680);

    // Check line 0 pixels 0 (red) and 1 (green).
    assert_eq!(&disp.rgba()[0..4], &[255, 0, 0, 255]);
    assert_eq!(&disp.rgba()[4..8], &[0, 255, 0, 255]);

    // Check $FC00 (offset $1C00 = 7,168 bytes -> line 89, byte 48 -> pixels 96 & 97).
    let off = (89 * SCREEN_W + 96) * 4;
    assert_eq!(&disp.rgba()[off..off + 4], &[0, 255, 0, 255]);
    assert_eq!(&disp.rgba()[off + 4..off + 8], &[255, 0, 0, 255]);
}
