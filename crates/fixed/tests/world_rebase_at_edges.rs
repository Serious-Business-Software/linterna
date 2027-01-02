//! `WorldPos::rebase` leaves each axis alone that is where it belongs, and moves the other.

use fixed::{Fx, WorldPos};

const CHUNK: i32 = 1 << 26;

#[test]
fn each_axis_moves_by_itself_and_only_past_an_edge() {
    let wanted = [
        (0, 0, 0),
        (1, 0, 1),
        (CHUNK - 1, 0, CHUNK - 1),
        (CHUNK, 1, 0),
        (-1, -1, CHUNK - 1),
        (-CHUNK, -1, 0),
        (i32::MAX, 31, CHUNK - 1),
        (i32::MIN, -32, 0),
    ];
    for (x, x_chunks, x_local) in wanted {
        for (y, y_chunks, y_local) in wanted {
            let chunk = [7, -9];
            let pos = WorldPos {
                chunk,
                local: [Fx(x), Fx(y)],
            };
            let want = WorldPos {
                chunk: [chunk[0] + x_chunks, chunk[1] + y_chunks],
                local: [Fx(x_local), Fx(y_local)],
            };
            assert_eq!(pos.rebase(), want, "{x} {y}");
            assert_eq!(want.rebase(), want);
        }
    }
}
