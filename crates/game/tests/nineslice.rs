//! Nine-slice panels keep their corner pieces square and stretch only the edges and centre.

use fixed::{Fx, Vec2Fx};
use game::draw::SourceRect;
use game::nineslice::NineSlice;

/// A 12x12 frame with 4 pixel corners.
fn slice() -> NineSlice {
    NineSlice::new([12, 12], [4, 4], [4, 4])
}

/// A 200x100 panel: top-left (0, 0).
fn panel() -> [game::nineslice::NineSlicePiece; 9] {
    slice().pieces(Vec2Fx::new(Fx::from_int(200), Fx::from_int(100)))
}

#[test]
fn corners_keep_their_source_size() {
    let pieces = panel();
    for (index, at) in [(0, (0, 0)), (2, (196, 0)), (6, (0, 96)), (8, (196, 96))] {
        assert_eq!(
            pieces[index].dest,
            [
                Fx::from_int(at.0),
                Fx::from_int(at.1),
                Fx::from_int(4),
                Fx::from_int(4)
            ],
            "piece {index}"
        );
        assert_eq!(
            pieces[index].source,
            SourceRect::new(4 * (index as u16 % 3), 4 * (index as u16 / 3), 4, 4)
        );
    }
}

#[test]
fn edges_and_centre_stretch_between_the_corners() {
    let pieces = panel();
    assert_eq!(
        pieces[1].dest,
        [
            Fx::from_int(4),
            Fx::ZERO,
            Fx::from_int(192),
            Fx::from_int(4)
        ]
    );
    assert_eq!(
        pieces[3].dest,
        [Fx::ZERO, Fx::from_int(4), Fx::from_int(4), Fx::from_int(92)]
    );
    assert_eq!(
        pieces[4].dest,
        [
            Fx::from_int(4),
            Fx::from_int(4),
            Fx::from_int(192),
            Fx::from_int(92)
        ]
    );
    assert_eq!(pieces[1].source, SourceRect::new(4, 0, 4, 4));
    assert_eq!(pieces[3].source, SourceRect::new(0, 4, 4, 4));
    assert_eq!(pieces[4].source, SourceRect::new(4, 4, 4, 4));
}

#[test]
fn source_and_destination_edges_tile_the_whole_frame() {
    let pieces = panel();
    let total: i64 = pieces
        .iter()
        .map(|p| i64::from(p.dest[2].raw()) * i64::from(p.dest[3].raw()))
        .sum();
    assert_eq!(total, (200i64 * 100) << 32);
    let source: i32 = pieces
        .iter()
        .map(|p| i32::from(p.source.w) * i32::from(p.source.h))
        .sum();
    assert_eq!(source, 144);
    for piece in &pieces {
        let right = i64::from(piece.dest[0].raw()) + i64::from(piece.dest[2].raw());
        let bottom = i64::from(piece.dest[1].raw()) + i64::from(piece.dest[3].raw());
        assert!(right <= 200 << 16);
        assert!(bottom <= 100 << 16);
        let source_right = u32::from(piece.source.x) + u32::from(piece.source.w);
        let source_bottom = u32::from(piece.source.y) + u32::from(piece.source.h);
        assert!(source_right <= 12);
        assert!(source_bottom <= 12);
    }
}
