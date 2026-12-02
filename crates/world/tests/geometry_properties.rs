use std::cmp::Ordering;

use fixed::{CHUNK_SHIFT, Fx, Vec2Fx, WorldPos};
use game::TickCtx;
use world::{
    Chunk, ChunkCoord, RayHit, Tile, TileCoord, TileMap, WorldAabb, line_of_sight, raycast,
    sweep_aabb,
};

const UNIT: i64 = Fx::ONE.raw() as i64;
const WALL: Tile = Tile {
    id: 1,
    solid: true,
    opaque: true,
};

fn position(raw: [i64; 2]) -> WorldPos {
    let chunk_size = 1 << CHUNK_SHIFT;
    WorldPos {
        chunk: raw.map(|v| (v >> CHUNK_SHIFT) as i32),
        local: raw.map(|v| Fx(v.rem_euclid(chunk_size) as i32)),
    }
}

fn raw_position(pos: WorldPos) -> [i64; 2] {
    std::array::from_fn(|axis| {
        (i64::from(pos.chunk[axis]) << CHUNK_SHIFT) + i64::from(pos.local[axis].raw())
    })
}

fn motion(raw: [i64; 2]) -> Vec2Fx {
    Vec2Fx::new(Fx(raw[0] as i32), Fx(raw[1] as i32))
}

fn empty(_: u32, _: ChunkCoord) -> Chunk {
    Chunk::filled(Tile::EMPTY)
}

fn map_from(cells: &[(TileCoord, Tile)]) -> TileMap {
    let mut map = TileMap::new(0, 1, empty);
    for &(coord, tile) in cells {
        map.set(coord, tile);
    }
    map
}

fn random_cells(ctx: &TickCtx, center: [i32; 2]) -> Vec<(TileCoord, Tile)> {
    let mut cells = Vec::new();
    for y in -7..=7 {
        for x in -7..=7 {
            let flags = ctx.rand(0, ((y + 7) * 15 + x + 7) as u32) % 32;
            if flags < 4 {
                cells.push((
                    TileCoord {
                        x: center[0] + x,
                        y: center[1] + y,
                    },
                    Tile {
                        id: 1,
                        solid: flags != 1,
                        opaque: flags != 0,
                    },
                ));
            }
        }
    }
    cells
}

fn sample_raw(ctx: &TickCtx, id: u32) -> i64 {
    let cell = i64::from(ctx.rand(1, id) % 11) - 5;
    let offset = match ctx.rand(2, id) % 4 {
        0 => 0,
        1 => 1,
        2 => UNIT - 1,
        _ => i64::from(ctx.rand(3, id)) % UNIT,
    };
    cell * UNIT + offset
}

// All denominators are positive. Cross multiplication preserves exact ties.
#[derive(Clone, Copy)]
struct Time(i128, i128);

impl Time {
    fn cmp(self, other: Self) -> Ordering {
        (self.0 * other.1).cmp(&(other.0 * self.1))
    }
}

fn cell_min(tile: TileCoord) -> [i64; 2] {
    [tile.x, tile.y].map(|v| i64::from(v) * UNIT)
}

fn closed_cell_entry(origin: [i64; 2], delta: [i64; 2], tile: TileCoord) -> Option<Time> {
    let min = cell_min(tile);
    // The first point inside a cell is the start or a crossing of one of its four edges.
    let edge_times = (0..2).filter(|&axis| delta[axis] != 0).flat_map(|axis| {
        [min[axis], min[axis] + UNIT].map(|edge| {
            Time(
                i128::from((edge - origin[axis]) * delta[axis].signum()),
                i128::from(delta[axis].abs()),
            )
        })
    });
    std::iter::once(Time(0, 1))
        .chain(edge_times)
        .filter(|&Time(n, d)| {
            (0..=d).contains(&n)
                && (0..2).all(|axis| {
                    let point = i128::from(origin[axis]) * d + i128::from(delta[axis]) * n;
                    let low = i128::from(min[axis]) * d;
                    (low..=low + i128::from(UNIT) * d).contains(&point)
                })
        })
        .min_by(|a, b| a.cmp(*b))
}

#[test]
fn dda_matches_closed_cells_and_sight_is_symmetric() {
    let anchors = [
        [0, 0],
        [-16, 16],
        [1024, -1024],
        [i32::MIN + 7, i32::MAX - 7],
    ];
    for (case, center) in (0..512).zip(anchors.into_iter().cycle()) {
        let ctx = TickCtx::new(0x4153_952d, case);
        let cells = random_cells(&ctx, center);
        let map = map_from(&cells);
        let base = center.map(|v| i64::from(v) * UNIT);
        let mut start = std::array::from_fn(|axis| base[axis] + sample_raw(&ctx, axis as u32));
        let mut end = std::array::from_fn(|axis| base[axis] + sample_raw(&ctx, 2 + axis as u32));
        match case % 7 {
            0 => end = start,
            1 => {
                start[0] = base[0];
                end[0] = base[0];
            }
            2 => {
                start[1] = base[1];
                end[1] = base[1];
            }
            3 => {
                start = base.map(|v| v - 3 * UNIT);
                let sign = if ctx.rand(4, 0) & 1 == 0 { 1 } else { -1 };
                start[1] = base[1] - sign * 3 * UNIT;
                end = [base[0] + 3 * UNIT, base[1] + sign * 3 * UNIT];
            }
            _ => {}
        }

        for (origin, end) in [(start, end), (end, start)] {
            let delta = std::array::from_fn(|axis| end[axis] - origin[axis]);
            let mut touched = cells.iter().filter_map(|&(tile, flags)| {
                closed_cell_entry(origin, delta, tile).map(|time| (time, tile, flags))
            });
            let expected_hit = touched
                .clone()
                .filter(|(_, _, flags)| flags.solid)
                .min_by(|(a, first, _), (b, second, _)| {
                    a.cmp(*b)
                        .then_with(|| (first.x, first.y).cmp(&(second.x, second.y)))
                })
                .map(|(Time(n, d), tile, _)| {
                    let square: i128 = delta.into_iter().map(|v| i128::from(v).pow(2)).sum();
                    let distance = ((square * n * n / (d * d)) as u128).isqrt();
                    RayHit {
                        tile,
                        distance: Fx(distance as i32),
                    }
                });
            let expected_visible = !touched.any(|(_, _, flags)| flags.opaque);
            let (from, to) = (position(origin), position(end));
            assert_eq!(raycast(&map, from, to), Ok(expected_hit), "ray case {case}");
            let visible = line_of_sight(&map, from, to);
            assert_eq!(visible, Ok(expected_visible), "sight case {case}");
            assert_eq!(visible, line_of_sight(&map, to, from), "sight case {case}");
        }
    }
}

fn penetrates(bounds: WorldAabb, tile: TileCoord) -> bool {
    let min = raw_position(bounds.min());
    let max = raw_position(bounds.max());
    let cell = cell_min(tile);
    (0..2).all(|axis| min[axis] < cell[axis] + UNIT && cell[axis] < max[axis])
}

#[test]
fn sweeps_stay_clear_and_respect_requested_motion() {
    for case in 0..512 {
        let ctx = TickCtx::new(0x79fa_b5ae, case);
        let start = std::array::from_fn(|axis| sample_raw(&ctx, axis as u32) / 2);
        let end = std::array::from_fn(|axis| {
            start[axis] + 1 + i64::from(ctx.rand(4, axis as u32)) % (3 * UNIT)
        });
        let bounds = WorldAabb::new(position(start), position(end)).unwrap();
        let mut cells = random_cells(&ctx, [0, 0]);
        cells.retain(|&(tile, flags)| flags.solid && !penetrates(bounds, tile));
        let map = map_from(&cells);
        let delta = std::array::from_fn(|axis| sample_raw(&ctx, 2 + axis as u32));
        let hit = sweep_aabb(&map, bounds, motion(delta)).unwrap();
        let result = raw_position(hit.bounds.min());
        assert!(
            cells.iter().all(|&(tile, _)| !penetrates(hit.bounds, tile)),
            "penetration in sweep case {case}"
        );
        for axis in 0..2 {
            let advance = result[axis] - start[axis];
            assert!(
                (delta[axis].min(0)..=delta[axis].max(0)).contains(&advance),
                "motion exceeded request on axis {axis} in sweep case {case}"
            );
            if !hit.blocked[axis] {
                assert_eq!(advance, delta[axis], "axis {axis} in sweep case {case}");
            }
        }
    }
}

#[test]
fn full_speed_axis_sweeps_match_unit_steps() {
    for case in 0..96 {
        let ctx = TickCtx::new(0x130d_285a, case);
        let axis = case as usize % 2;
        let sign = if case & 2 == 0 { -1 } else { 1 };
        let start = std::array::from_fn(|i| sample_raw(&ctx, i as u32));
        let bounds = WorldAabb::new(position(start), position(start.map(|v| v + UNIT))).unwrap();
        let mut step = [0; 2];
        step[axis] = sign * UNIT;
        let mut wall = start.map(|v| v.div_euclid(UNIT) as i32);
        wall[axis] += sign as i32 * (2 + (ctx.rand(4, 0) % 73) as i32);
        let map = map_from(&[(
            TileCoord {
                x: wall[0],
                y: wall[1],
            },
            WALL,
        )]);

        let full = sweep_aabb(&map, bounds, motion(step.map(|v| v * 64))).unwrap();
        let mut repeated = bounds;
        let mut blocked = [false; 2];
        for _ in 0..64 {
            let hit = sweep_aabb(&map, repeated, motion(step)).unwrap();
            repeated = hit.bounds;
            blocked[axis] |= hit.blocked[axis];
        }
        assert_eq!(
            (full.bounds, full.blocked),
            (repeated, blocked),
            "case {case}"
        );
    }
}

#[test]
fn aligned_and_offset_boxes_slide_along_contiguous_faces() {
    for case in 0..64 {
        let ctx = TickCtx::new(0x3dc2_42fd, case);
        let normal = case as usize % 2;
        let tangent = 1 - normal;
        let side = if case & 2 == 0 { -1 } else { 1 };
        let direction = if case & 4 == 0 { -1 } else { 1 };
        let offset = i64::from(case >= 32);
        let anchor: [i32; 2] = std::array::from_fn(|i| (ctx.rand(4, i as u32) % 65) as i32 - 32);
        let distance = 1 + (ctx.rand(4, 2) % 5) as i32;
        let cells: Vec<_> = (-1..=distance + 1)
            .map(|along| {
                let mut cell = anchor;
                cell[normal] += side;
                cell[tangent] += direction * along;
                (
                    TileCoord {
                        x: cell[0],
                        y: cell[1],
                    },
                    WALL,
                )
            })
            .collect();
        let map = map_from(&cells);
        let start = std::array::from_fn(|axis| {
            i64::from(anchor[axis]) * UNIT + if axis == tangent { offset } else { 0 }
        });
        let bounds = WorldAabb::new(position(start), position(start.map(|v| v + UNIT))).unwrap();
        let mut delta = [i64::from(direction * distance) * UNIT; 2];
        delta[normal] = i64::from(side) * UNIT;
        let hit = sweep_aabb(&map, bounds, motion(delta)).unwrap();
        let mut end = start;
        end[tangent] += delta[tangent];
        let expected = WorldAabb::new(position(end), position(end.map(|v| v + UNIT))).unwrap();
        assert_eq!(hit.bounds, expected, "slide case {case}");
        assert_eq!(hit.blocked, [normal == 0, normal == 1], "slide case {case}");
    }
}
