//! Start, exit and the traversability verdict for a stitched level (room generator contract,
//! rules 9 (fit part), 24 and 24a).

use super::reach::index;
use super::{Failure, Level, Movement, ObjectKind, ReachGrid, RoomTemplate};
use crate::import::{PropertyMap, PropertyValue};
use crate::{Chunk, ChunkCoord, Tile, TileCoord, TileMap, TileRect};
use fixed::Fx;
use std::collections::VecDeque;

/// An object's cell (rule 24): the cell above the middle of its bottom edge.
pub fn object_cell(x: Fx, y: Fx, width: Fx, height: Fx) -> TileCoord {
    let mid = i64::from(x.raw()) + i64::from(width.raw()) / 2;
    let bottom = i64::from(y.raw()) + i64::from(height.raw());
    TileCoord {
        x: (mid >> 16) as i32,
        y: ((bottom + 0xFFFF) >> 16) as i32 - 1,
    }
}

fn is_player(props: &PropertyMap) -> bool {
    matches!(props.get("kind"), Some(PropertyValue::String(k)) if k == "player")
}

/// Fills `level.start`, `level.exit`, `stats.path_steps` and `stats.reachable_cells`, and
/// checks that every required room is reached (and, with `two_way`, can get back to the exit).
/// Under `Movement::None` the start and exit are found as for top-down and nothing is checked.
pub fn check_level(level: &mut Level, movement: Movement, two_way: bool) -> Result<(), Failure> {
    let rects: Vec<TileRect> = level.rooms.iter().map(|r| r.rect).collect();
    let checked = !matches!(movement, Movement::None);
    // Under `None` the area can pass the cell limit, so only the rooms the answer needs are read.
    let grid = |area| ReachGrid::new(&level.tiles, &rects, area, movement_or_top(movement));
    let full = if checked {
        Some(grid(level.bounds)?)
    } else {
        None
    };
    let entrance = &level.rooms[0];
    let exit_room = level
        .rooms
        .iter()
        .find(|r| {
            r.main_path
                && !level
                    .rooms
                    .iter()
                    .any(|c| c.main_path && c.parent == Some(r.node))
        })
        .unwrap_or(entrance);
    let node_of = |g: &ReachGrid, x, y, w, h| g.landing(object_cell(x, y, w, h));
    let in_room = |room: u32| level.objects.iter().filter(move |o| o.room == room);
    let waypoints =
        |room: u32| in_room(room).filter(|o| o.kind == ObjectKind::Marker && o.class == "waypoint");

    let local;
    let g = match &full {
        Some(g) => g,
        None => {
            local = grid(entrance.rect)?;
            &local
        }
    };
    let player =
        in_room(entrance.node).find(|o| o.kind == ObjectKind::Spawn && is_player(&o.properties));
    let start = player
        .or_else(|| waypoints(entrance.node).next())
        .map(|o| node_of(g, o.x, o.y, o.width, o.height))
        .unwrap_or_else(|| first_node(g, entrance.rect));
    let Some(start) = start else {
        return Err(Failure::Reach(format!(
            "room 0 ({}) has no start",
            entrance.template
        )));
    };
    level.start = Some(start);
    let Some(g) = full.as_ref() else {
        let g = grid(exit_room.rect)?;
        let first = waypoints(exit_room.node).next();
        level.exit = first.and_then(|o| node_of(&g, o.x, o.y, o.width, o.height));
        level.exit = level.exit.or_else(|| first_node(&g, exit_room.rect));
        return Ok(());
    };

    let reach = g.search(start)?;
    let exits: Vec<TileCoord> = match waypoints(exit_room.node).next() {
        Some(o) => node_of(g, o.x, o.y, o.width, o.height)
            .into_iter()
            .collect(),
        None => cells(exit_room.rect).filter(|&c| g.is_node(c)).collect(),
    };
    let best = exits
        .iter()
        .filter_map(|&c| Some((reach.steps(c)?, c)))
        .min_by_key(|&(s, c)| (s, c.y, c.x));
    level.exit = best.map(|(_, c)| c);
    level.stats.path_steps = best.map(|(s, _)| s);
    level.stats.reachable_cells = reach.reached() as u32;
    if best.is_none() {
        let (n, t) = (exit_room.node, &exit_room.template);
        return Err(Failure::Reach(format!("room {n} ({t}) is not reached")));
    }
    let back = if two_way {
        Some(reaches_back(g.area(), reach.moves(), &exits))
    } else {
        None
    };
    let good = |c: TileCoord| {
        let back_ok = back
            .as_ref()
            .is_none_or(|b| index(g.area(), c).is_some_and(|i| b[i]));
        reach.steps(c).is_some() && back_ok
    };
    for room in level
        .rooms
        .iter()
        .filter(|r| r.required || r.node == exit_room.node)
    {
        let marks: Vec<_> = waypoints(room.node).collect();
        let ok = if marks.is_empty() {
            cells(room.rect).any(|c| g.is_node(c) && good(c))
        } else {
            marks
                .iter()
                .all(|o| node_of(g, o.x, o.y, o.width, o.height).is_some_and(good))
        };
        if !ok {
            let why = if back.is_some() && cells(room.rect).any(|c| reach.steps(c).is_some()) {
                "cannot get back to the exit"
            } else {
                "is not reached"
            };
            return Err(Failure::Reach(format!(
                "room {} ({}) {why}",
                room.node, room.template
            )));
        }
    }
    Ok(())
}

fn movement_or_top(movement: Movement) -> Movement {
    match movement {
        Movement::None => Movement::TopDown,
        m => m,
    }
}

fn cells(r: TileRect) -> impl Iterator<Item = TileCoord> {
    let (w, h) = (r.size[0] as i32, r.size[1] as i32);
    (0..h).flat_map(move |y| {
        (0..w).map(move |x| TileCoord {
            x: r.min.x + x,
            y: r.min.y + y,
        })
    })
}

fn first_node(g: &ReachGrid, r: TileRect) -> Option<TileCoord> {
    cells(r).find(|&c| g.is_node(c))
}

/// Marks every cell that can reach one of `exits` by the kept moves (rule 24a).
fn reaches_back(area: TileRect, moves: &[[u32; 2]], exits: &[TileCoord]) -> Vec<bool> {
    let n = area.size[0] as usize * area.size[1] as usize;
    let mut start = vec![0u32; n + 1];
    for &[_, to] in moves {
        start[to as usize + 1] += 1;
    }
    for i in 0..n {
        start[i + 1] += start[i];
    }
    let mut fill = start.clone();
    let mut from = vec![0u32; moves.len()];
    for &[a, to] in moves {
        from[fill[to as usize] as usize] = a;
        fill[to as usize] += 1;
    }
    let mut back = vec![false; n];
    let mut queue: VecDeque<usize> = exits.iter().filter_map(|&c| index(area, c)).collect();
    for &i in &queue {
        back[i] = true;
    }
    while let Some(i) = queue.pop_front() {
        for &a in &from[start[i] as usize..start[i + 1] as usize] {
            if !back[a as usize] {
                back[a as usize] = true;
                queue.push_back(a as usize);
            }
        }
    }
    back
}

fn empty(_: u32, _: ChunkCoord) -> Chunk {
    Chunk::filled(Tile::EMPTY)
}

/// Rule 9's fit check for one template: its `player` spawns and `waypoint`s must fit the
/// player and, in a platformer, land inside the template. Each object is checked against the
/// collision layers that are not variants plus those of its own option, one-way ledges as
/// ledges; cells outside the template are open.
pub fn check_spots(t: &RoomTemplate, movement: Movement) -> Result<(), String> {
    let height = match movement {
        Movement::None => return Ok(()),
        Movement::TopDown => 1,
        Movement::Platformer(p) => p.height as i32,
    };
    let [w, h] = t.size;
    let spots = t.objects.iter().filter(|o| {
        (o.kind == ObjectKind::Spawn && is_player(&o.properties))
            || (o.kind == ObjectKind::Marker && o.class == "waypoint")
    });
    for o in spots {
        let mut tiles = TileMap::new(0, 0, empty);
        let layers = t
            .layers
            .iter()
            .filter(|l| l.collision && (l.variant.is_none() || l.variant == o.variant));
        for l in layers {
            for (i, &id) in l.tiles.iter().enumerate().filter(|&(_, &id)| id != 0) {
                let at = TileCoord {
                    x: (i as u32 % w) as i32,
                    y: (i as u32 / w) as i32,
                };
                let solid = !t.one_way.contains(&id);
                if solid || !tiles.get(at).solid {
                    let opaque = solid;
                    tiles.set(at, Tile { id, solid, opaque });
                }
            }
        }
        let min = TileCoord { x: -1, y: -height };
        let area = TileRect {
            min,
            size: [w + 2, h + height as u32 + 1],
        };
        let grid = ReachGrid::new(&tiles, &[area], area, movement).map_err(|e| e.to_string())?;
        let cell = object_cell(o.x, o.y, o.width, o.height);
        let what = format!("{} {:?} at {cell:?}", o.class, o.name);
        if !grid.fits(cell) {
            return Err(format!("{what} does not fit the player"));
        }
        if grid.landing(cell).is_none_or(|c| c.y >= h as i32) {
            return Err(format!("{what} falls out of the template"));
        }
    }
    Ok(())
}
