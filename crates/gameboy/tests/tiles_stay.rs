//! A tile that a game made stays in video memory, so the console does not get the same tiles again every frame.

use fixed::{Fx, WorldPos};
use game::{Color, DrawList, View};
use gameboy::ppu::{
    ABI_BYTES, ABI_OFFSET_TILES, PpuState, TILE_BYTES, Tile2bpp, project_draw_list,
};

const FIRST: usize = 128;
const ROOM: usize = 128;

fn tile(number: usize) -> Tile2bpp {
    let mut bytes = [0x5A; TILE_BYTES];
    bytes[..2].copy_from_slice(&(number as u16).to_le_bytes());
    Tile2bpp(bytes)
}

/// Starts a frame, as every picture does.
fn next_frame(ppu: &mut PpuState) {
    let view = View {
        center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
        half_height: Fx::from_int(72),
    };
    project_draw_list(&DrawList::default(), view, Some(Color::Dim), ppu);
}

fn in_buffer(wire: &[u8], id: u8) -> &[u8] {
    let start = ABI_OFFSET_TILES + usize::from(id) * TILE_BYTES;
    &wire[start..start + TILE_BYTES]
}

#[test]
fn a_tile_is_sent_once_and_a_new_one_is_added_behind_it() {
    let mut ppu = PpuState::new();
    let mut wire = vec![0; ABI_BYTES];
    let mut sent = 0;
    next_frame(&mut ppu);
    let first = ppu.intern_tile(tile(1)).unwrap();
    ppu.write_abi_delta(&mut sent, &mut wire);
    let generation = ppu.tiles_generation;

    next_frame(&mut ppu);
    assert_eq!(ppu.intern_tile(tile(1)), Some(first));
    let second = ppu.intern_tile(tile(2)).unwrap();
    assert_eq!(second, first + 1);
    ppu.write_abi_delta(&mut sent, &mut wire);
    assert_eq!(ppu.tiles_generation, generation, "all tiles are sent again");
    assert_eq!(in_buffer(&wire, first), tile(1).as_bytes());
    assert_eq!(in_buffer(&wire, second), tile(2).as_bytes());
}

#[test]
fn old_tiles_make_room_only_when_a_new_one_does_not_fit() {
    let mut ppu = PpuState::new();
    next_frame(&mut ppu);
    for number in 0..ROOM {
        assert_eq!(ppu.intern_tile(tile(number)), Some((FIRST + number) as u8));
    }
    let generation = ppu.tiles_generation;
    next_frame(&mut ppu);
    assert_eq!(ppu.intern_tile(tile(5)), Some((FIRST + 5) as u8));
    assert_eq!(ppu.tiles_generation, generation);
    assert_eq!(
        ppu.intern_tile(tile(1000)),
        None,
        "there is no room in this frame"
    );

    next_frame(&mut ppu);
    assert_ne!(ppu.tiles_generation, generation);
    assert_eq!(ppu.intern_tile(tile(1000)), Some(FIRST as u8));
}

#[test]
fn a_picture_with_too_many_tiles_keeps_those_that_fit() {
    let mut ppu = PpuState::new();
    next_frame(&mut ppu);
    let mut generation = 0;
    for frame in 0..3 {
        for number in 0..ROOM + 1 {
            let id = ppu.intern_tile(tile(number));
            assert_eq!(id.is_some(), number < ROOM);
        }
        if frame > 0 {
            assert_eq!(ppu.tiles_generation, generation, "all tiles are sent again");
        }
        generation = ppu.tiles_generation;
        next_frame(&mut ppu);
    }
}
