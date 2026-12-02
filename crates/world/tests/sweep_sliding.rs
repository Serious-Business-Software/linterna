use fixed::{Fx, Vec2Fx, WorldPos};
use world::{Chunk, ChunkCoord, Tile, TileCoord, TileMap, WorldAabb, sweep_aabb};

const UNIT: i32 = Fx::ONE.raw();
const WALL: Tile = Tile {
    id: 1,
    solid: true,
    opaque: true,
};

fn empty(_: u32, _: ChunkCoord) -> Chunk {
    Chunk::filled(Tile::EMPTY)
}

fn unit_box(min: [i32; 2]) -> WorldAabb {
    let pos = |[x, y]: [i32; 2]| WorldPos::from_units(Fx(x), Fx(y));
    WorldAabb::new(pos(min), pos(min.map(|v| v + UNIT))).unwrap()
}

fn check_face_slide(normal: usize) {
    let tangent = 1 - normal;
    for approach in [-1, 1] {
        let mut map = TileMap::new(0, 1, empty);
        for along in -2..=2 {
            let mut tile = [0; 2];
            tile[normal] = approach;
            tile[tangent] = along;
            map.set(
                TileCoord {
                    x: tile[0],
                    y: tile[1],
                },
                WALL,
            );
        }

        for direction in [-1, 1] {
            for [gap, offset] in [[0, 0], [0, 1], [1, 0]] {
                let mut start = [offset; 2];
                start[normal] = -approach * gap;
                let mut motion = [direction * UNIT; 2];
                motion[normal] = approach * UNIT;
                let hit = sweep_aabb(
                    &map,
                    unit_box(start),
                    Vec2Fx::new(Fx(motion[0]), Fx(motion[1])),
                )
                .unwrap();

                let mut end = [0; 2];
                end[tangent] = offset + motion[tangent];
                let mut blocked = [false; 2];
                blocked[normal] = true;
                assert_eq!(
                    (hit.bounds, hit.blocked),
                    (unit_box(end), blocked),
                    "normal {normal}, approach {approach}, direction {direction}, gap {gap}, offset {offset}"
                );
            }
        }
    }
}

#[test]
fn slides_along_wall_in_both_directions() {
    check_face_slide(0);
}

#[test]
fn slides_along_floor_and_ceiling_in_both_directions() {
    check_face_slide(1);
}

#[test]
fn lone_corner_blocks_both_axes() {
    let mut map = TileMap::new(0, 1, empty);
    map.set(TileCoord { x: 2, y: 2 }, WALL);
    let hit = sweep_aabb(
        &map,
        unit_box([0, 0]),
        Vec2Fx::new(Fx(2 * UNIT), Fx(2 * UNIT)),
    )
    .unwrap();
    assert_eq!(hit.bounds, unit_box([UNIT, UNIT]));
    assert_eq!(hit.blocked, [true, true]);
}
