//! What the cartridge sends first of a picture that needs more than one pause of the display.

use star_knight::runner;

#[test]
fn tiles_arrive_before_the_sprites_that_show_them() {
    // The first picture needs more than one pause of the display, and the cartridge sends it in the order of this list.
    let runner = runner(1).unwrap();
    let block = runner.ppu_frame().show_block();
    let sent: Vec<u16> = block[32..]
        .chunks_exact(8)
        .take(usize::from(block[0]))
        .map(|transfer| u16::from_le_bytes([transfer[4], transfer[5]]))
        .collect();
    // Tiles are below 0x3000, then come the maps, the colours from 0x8000, and the sprites from 0xC000.
    let kind = |to: u16| match to {
        0..0x3000 | 0x4000..0x8000 => 0,
        0x3000..0x4000 => 1,
        0x8000..0xC000 => 2,
        _ => 3,
    };
    let kinds: Vec<u32> = sent.into_iter().map(kind).collect();
    assert!(kinds.is_sorted(), "{kinds:?}");
    assert!((0..4).all(|k| kinds.contains(&k)), "{kinds:?}");
}
