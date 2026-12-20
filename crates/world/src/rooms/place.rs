//! Placing rooms so their doors meet (contract rule 12).

use fixed::Rng;

use super::graph::pick_weighted;
use super::{Failure, GraphNode, Recipe, RoomTemplate, Side, TemplateSet};
use crate::{TileCoord, TileRect};

/// The placement stream of an attempt (rule 10).
pub const PLACE_STREAM: u32 = 2;

/// Where a node's room went: its template (an index into the set) and its rectangle in level
/// tiles, with which of the template's doors are used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Placement {
    pub template: usize,
    pub rect: TileRect,
    pub used: Vec<bool>,
}

/// A graph edge as placed: the parent's door cells, in level tiles, on the parent's `side`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RoomLink {
    pub parent: u32,
    pub child: u32,
    pub side: Side,
    pub cells: TileRect,
}

/// `[min_x, min_y, max_x, max_y]`, half-open.
fn span(r: TileRect) -> [i64; 4] {
    let [x, y] = [i64::from(r.min.x), i64::from(r.min.y)];
    [x, y, x + i64::from(r.size[0]), y + i64::from(r.size[1])]
}

fn rect(x: i64, y: i64, t: &RoomTemplate) -> Option<TileRect> {
    let min = TileCoord {
        x: i32::try_from(x).ok()?,
        y: i32::try_from(y).ok()?,
    };
    Some(TileRect { min, size: t.size })
}

/// Places every node of `graph`, breadth first from the root (rule 12). Returns one placement
/// per node and the links in child order.
pub fn place_rooms(
    recipe: &Recipe,
    templates: &TemplateSet,
    graph: &[GraphNode],
    sub_seed: u32,
) -> Result<(Vec<Placement>, Vec<RoomLink>), Failure> {
    let mut rng = Rng::with_stream(sub_seed, PLACE_STREAM);
    let all = templates.templates();
    let children = |i: usize| (0..graph.len()).filter(move |&c| graph[c].parent == Some(i as u32));
    let degree = |i: usize| children(i).count() + usize::from(graph[i].parent.is_some());
    let usable = |i: usize| -> Vec<usize> {
        let tag = &graph[i].tag;
        let ok = |t: &RoomTemplate| {
            t.tags.contains(tag)
                && recipe.require_tags.iter().all(|r| t.tags.contains(r))
                && t.doors.len() >= degree(i)
        };
        (0..all.len()).filter(|&k| ok(&all[k])).collect()
    };
    let nowhere =
        |i: usize| Failure::Placement(format!("node {i} ({:?}) fits nowhere", graph[i].tag));
    let mut placed: Vec<Option<Placement>> = vec![None; graph.len()];
    let mut links = Vec::new();
    let root = graph
        .iter()
        .position(|n| n.parent.is_none())
        .ok_or_else(|| nowhere(0))?;
    let options = usable(root);
    if options.is_empty() {
        return Err(nowhere(root));
    }
    let weights: Vec<u32> = options.iter().map(|&k| all[k].weight).collect();
    let first = options[pick_weighted(&mut rng, &weights)];
    placed[root] = Some(Placement {
        template: first,
        rect: rect(0, 0, &all[first]).ok_or_else(|| nowhere(root))?,
        used: vec![false; all[first].doors.len()],
    });
    let mut bbox = span(placed[root].as_ref().unwrap().rect);
    let mut queue = std::collections::VecDeque::from([root]);
    while let Some(p) = queue.pop_front() {
        for c in children(p) {
            let parent = placed[p].clone().unwrap();
            let pt = &all[parent.template];
            let mut doors: Vec<usize> = (0..pt.doors.len()).filter(|&d| !parent.used[d]).collect();
            rng.shuffle(&mut doors);
            let mut left = usable(c);
            let mut order = Vec::new();
            while !left.is_empty() {
                let weights: Vec<u32> = left.iter().map(|&k| all[k].weight).collect();
                order.push(left.remove(pick_weighted(&mut rng, &weights)));
            }
            let shuffled: Vec<Vec<usize>> = order
                .iter()
                .map(|&k| {
                    let mut ds: Vec<usize> = (0..all[k].doors.len()).collect();
                    rng.shuffle(&mut ds);
                    ds
                })
                .collect();
            let [px, py, _, _] = span(parent.rect);
            let mut found = None;
            'scan: for &pd in &doors {
                let a = &pt.doors[pd];
                for (oi, &k) in order.iter().enumerate() {
                    let ct = &all[k];
                    for &cd in &shuffled[oi] {
                        let b = &ct.doors[cd];
                        if b.side != a.side.opposite() || b.width != a.width || b.kind != a.kind {
                            continue;
                        }
                        let shift = i64::from(a.offset) - i64::from(b.offset);
                        let (x, y) = match a.side {
                            Side::Right => (px + i64::from(pt.size[0]), py + shift),
                            Side::Left => (px - i64::from(ct.size[0]), py + shift),
                            Side::Bottom => (px + shift, py + i64::from(pt.size[1])),
                            Side::Top => (px + shift, py - i64::from(ct.size[1])),
                        };
                        let Some(r) = rect(x, y, ct) else { continue };
                        let s = span(r);
                        let overlaps = placed.iter().flatten().any(|o| {
                            let q = span(o.rect);
                            s[0] < q[2] && q[0] < s[2] && s[1] < q[3] && q[1] < s[3]
                        });
                        let joined = [
                            bbox[0].min(s[0]),
                            bbox[1].min(s[1]),
                            bbox[2].max(s[2]),
                            bbox[3].max(s[3]),
                        ];
                        let fits = joined[2] - joined[0] <= i64::from(recipe.bounds[0])
                            && joined[3] - joined[1] <= i64::from(recipe.bounds[1]);
                        if !overlaps && fits {
                            found = Some((pd, k, cd, r, joined));
                            break 'scan;
                        }
                    }
                }
            }
            let (pd, k, cd, r, joined) = found.ok_or_else(|| nowhere(c))?;
            bbox = joined;
            placed[p].as_mut().unwrap().used[pd] = true;
            let mut used = vec![false; all[k].doors.len()];
            used[cd] = true;
            placed[c] = Some(Placement {
                template: k,
                rect: r,
                used,
            });
            let door = &pt.doors[pd];
            let [dx, dy] = pt.door_cells(door).next().expect("a door has a cell");
            let (w, h) = match door.side {
                Side::Left | Side::Right => (1, door.width),
                Side::Top | Side::Bottom => (door.width, 1),
            };
            let min = TileCoord {
                x: (px + i64::from(dx)) as i32,
                y: (py + i64::from(dy)) as i32,
            };
            links.push(RoomLink {
                parent: p as u32,
                child: c as u32,
                side: door.side,
                cells: TileRect { min, size: [w, h] },
            });
            queue.push_back(c);
        }
    }
    links.sort_by_key(|l| l.child);
    Ok((placed.into_iter().map(|p| p.unwrap()).collect(), links))
}
