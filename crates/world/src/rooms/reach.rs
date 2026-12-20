//! Traversability: nodes, moves and the breadth-first search (contract rules 19 to 23).

use std::collections::VecDeque;

use super::{Failure, MAX_REACH_CELLS, Movement};
use crate::{TileCoord, TileMap, TileRect};

/// The most moves a search keeps for the two-way check (rule 23).
pub const MAX_REACH_MOVES: usize = 1 << 24;

const NONE: u32 = u32::MAX;

/// The cells of an area classified for one movement profile: what fits the player, where it can
/// stand or cling, and where a fall lands. Cells outside the area or in no room are solid.
#[derive(Clone, Debug)]
pub struct ReachGrid {
    area: TileRect,
    movement: Movement,
    solid: Vec<bool>,
    ledge: Vec<bool>,
    fits: Vec<bool>,
    node: Vec<bool>,
    wall: Vec<bool>,
    landing: Vec<u32>,
    catch: Vec<u32>,
}

/// The result of a search: each reached node's step count and the moves between reached nodes.
#[derive(Clone, Debug)]
pub struct Reach {
    area: TileRect,
    steps: Vec<u32>,
    moves: Vec<[u32; 2]>,
}

impl ReachGrid {
    /// Classifies `area` of `tiles`, with every cell outside the `rooms` rectangles solid.
    pub fn new(
        tiles: &TileMap,
        rooms: &[TileRect],
        area: TileRect,
        movement: Movement,
    ) -> Result<Self, Failure> {
        let [w, h] = area.size.map(|s| s as usize);
        if (w as u64) * (h as u64) > MAX_REACH_CELLS {
            return Err(Failure::Reach(format!(
                "{w} by {h} is over the 2^20-cell limit"
            )));
        }
        let mut solid = vec![true; w * h];
        let mut ledge = vec![false; w * h];
        for r in rooms {
            for y in r.min.y..r.min.y + r.size[1] as i32 {
                for x in r.min.x..r.min.x + r.size[0] as i32 {
                    let at = TileCoord { x, y };
                    if let Some(i) = index(area, at) {
                        let tile = tiles.get(at);
                        solid[i] = tile.solid;
                        ledge[i] = !tile.solid && tile.id != 0;
                    }
                }
            }
        }
        let (height, wall_jump) = match movement {
            Movement::Platformer(p) => (p.height as usize, p.wall_jump),
            Movement::None | Movement::TopDown => (1, false),
        };
        let platformer = matches!(movement, Movement::Platformer(_));
        let is_solid = |x: isize, y: isize| {
            x < 0
                || y < 0
                || x >= w as isize
                || y >= h as isize
                || solid[y as usize * w + x as usize]
        };
        // A one-way ledge is open, except that feet can rest on it.
        let floor = |x: isize, y: isize| is_solid(x, y) || ledge[y as usize * w + x as usize];
        let mut fits = vec![false; w * h];
        let (mut node, mut wall) = (vec![false; w * h], vec![false; w * h]);
        for y in 0..h as isize {
            for x in 0..w as isize {
                let i = y as usize * w + x as usize;
                fits[i] = (0..height as isize).all(|k| !is_solid(x, y - k));
                let standing = fits[i] && floor(x, y + 1);
                wall[i] =
                    wall_jump && fits[i] && !standing && (is_solid(x - 1, y) || is_solid(x + 1, y));
                node[i] = if platformer {
                    standing || wall[i]
                } else {
                    fits[i]
                };
            }
        }
        let (mut landing, mut catch) = (vec![NONE; w * h], vec![NONE; w * h]);
        for x in 0..w {
            for y in (0..h).rev() {
                let i = y * w + x;
                if !fits[i] {
                    continue;
                }
                let below = |v: &Vec<u32>| if y + 1 < h { v[i + w] } else { NONE };
                landing[i] = if node[i] && !wall[i] {
                    i as u32
                } else {
                    below(&landing)
                };
                catch[i] = if node[i] { i as u32 } else { below(&catch) };
            }
        }
        Ok(Self {
            area,
            movement,
            solid,
            ledge,
            fits,
            node,
            wall,
            landing,
            catch,
        })
    }

    pub fn area(&self) -> TileRect {
        self.area
    }

    /// Whether `at` is inside the area and fits the player.
    pub fn fits(&self, at: TileCoord) -> bool {
        index(self.area, at).is_some_and(|i| self.fits[i])
    }

    /// Whether `at` is a node: a standing or wall cell (platformer) or an open cell (top-down).
    pub fn is_node(&self, at: TileCoord) -> bool {
        index(self.area, at).is_some_and(|i| self.node[i])
    }

    /// Where a fall from `at` lands (platformer), or `at` itself when it is a node (top-down).
    pub fn landing(&self, at: TileCoord) -> Option<TileCoord> {
        let i = index(self.area, at)?;
        let platformer = matches!(self.movement, Movement::Platformer(_));
        let target = if platformer {
            self.landing[i]
        } else if self.node[i] {
            i as u32
        } else {
            NONE
        };
        (target != NONE).then(|| coord(self.area, target as usize))
    }

    /// Breadth-first search over moves from the node `start` (rule 23).
    pub fn search(&self, start: TileCoord) -> Result<Reach, Failure> {
        let w = self.area.size[0] as usize;
        let Some(first) = index(self.area, start).filter(|&i| self.node[i]) else {
            return Err(Failure::Reach(format!("the start {start:?} is not a node")));
        };
        let mut steps = vec![NONE; self.node.len()];
        let mut moves = Vec::new();
        let mut queue = VecDeque::from([first]);
        steps[first] = 0;
        let mut targets = Vec::new();
        while let Some(i) = queue.pop_front() {
            targets.clear();
            self.moves_from(i % w, i / w, &mut targets);
            for &t in &targets {
                if t == i as u32 {
                    continue;
                }
                if moves.len() == MAX_REACH_MOVES {
                    return Err(Failure::Reach("more than 2^24 moves to keep".into()));
                }
                moves.push([i as u32, t]);
                if steps[t as usize] == NONE {
                    steps[t as usize] = steps[i] + 1;
                    queue.push_back(t as usize);
                }
            }
        }
        Ok(Reach {
            area: self.area,
            steps,
            moves,
        })
    }

    /// The targets of every move from node `(x, y)`, in rule 23's order.
    fn moves_from(&self, x: usize, y: usize, out: &mut Vec<u32>) {
        let [w, h] = self.area.size.map(|s| s as usize);
        let at = |x: usize, y: usize| y * w + x;
        let Movement::Platformer(p) = self.movement else {
            let steps = [(0, -1), (-1, 0), (1, 0), (0, 1)];
            for (dx, dy) in steps {
                let (nx, ny) = (x as isize + dx, y as isize + dy);
                if nx >= 0
                    && ny >= 0
                    && (nx as usize) < w
                    && (ny as usize) < h
                    && self.node[at(nx as usize, ny as usize)]
                {
                    out.push(at(nx as usize, ny as usize) as u32);
                }
            }
            return;
        };
        let i = at(x, y);
        let (mut pos, mut neg) = (true, true);
        if self.wall[i] {
            if y + 1 < h && self.landing[i + w] != NONE {
                out.push(self.landing[i + w]);
            }
            pos = x == 0 || self.solid[i - 1];
            neg = x + 1 == w || self.solid[i + 1];
        } else if y + 1 < h && self.ledge[i + w] && self.landing[i + w] != NONE {
            // Dropping through the one-way ledge underfoot.
            out.push(self.landing[i + w]);
        }
        let reach = (p.jump_distance + p.dash + 1) as usize;
        for u in 0..=p.jump_height as usize {
            if u > y || !self.fits[at(x, y - u)] {
                break;
            }
            let row = y - u;
            if !self.wall[i] && self.catch[at(x, row)] != NONE {
                out.push(self.catch[at(x, row)]);
            }
            let (mut open_pos, mut open_neg) = (pos, neg);
            for d in 1..=reach {
                if open_pos {
                    open_pos = x + d < w && self.fits[at(x + d, row)];
                    if open_pos && self.catch[at(x + d, row)] != NONE {
                        out.push(self.catch[at(x + d, row)]);
                    }
                }
                if open_neg {
                    open_neg = d <= x && self.fits[at(x - d, row)];
                    if open_neg && self.catch[at(x - d, row)] != NONE {
                        out.push(self.catch[at(x - d, row)]);
                    }
                }
            }
        }
    }
}

impl Reach {
    /// The fewest moves from the start to the node `at`, or `None` when it was not reached.
    pub fn steps(&self, at: TileCoord) -> Option<u32> {
        let s = self.steps[index(self.area, at)?];
        (s != NONE).then_some(s)
    }

    /// How many nodes were reached, the start included.
    pub fn reached(&self) -> usize {
        self.steps.iter().filter(|&&s| s != NONE).count()
    }

    /// Every kept move, as `(from, to)` cell indices in the area, row by row.
    pub fn moves(&self) -> &[[u32; 2]] {
        &self.moves
    }
}

pub(super) fn index(area: TileRect, at: TileCoord) -> Option<usize> {
    let x = usize::try_from(i64::from(at.x) - i64::from(area.min.x)).ok()?;
    let y = usize::try_from(i64::from(at.y) - i64::from(area.min.y)).ok()?;
    (x < area.size[0] as usize && y < area.size[1] as usize).then(|| y * area.size[0] as usize + x)
}

fn coord(area: TileRect, i: usize) -> TileCoord {
    let w = area.size[0] as usize;
    TileCoord {
        x: area.min.x + (i % w) as i32,
        y: area.min.y + (i / w) as i32,
    }
}
