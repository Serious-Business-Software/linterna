//! Navigation grid, BFS pathing, line-of-sight, and JSON state parsing for survival bots.

use std::collections::{BTreeMap, VecDeque};

use anyhow::Context;
use fixed::Fx;
use serde_json::Value;
use survival::{DoorState, Layout, OpeningKind, layout};

pub const SIDE: i32 = 64;
pub const FX_ONE: i64 = Fx::ONE.raw() as i64;
const CHUNK_RAW: i64 = 1024 * FX_ONE;
const DIRS: [[i32; 2]; 4] = [[1, 0], [-1, 0], [0, 1], [0, -1]];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BotItem {
    Food,
    Water,
    Knife,
    Bat,
    Crowbar,
    Gun(u8),
    Torch,
    Furniture,
}

#[derive(Clone, Copy, Debug)]
pub struct BotZombie {
    pub pos: [i64; 2],
    pub tile: [i32; 2],
}

pub struct Obs {
    pub clock: u32,
    pub day_ticks: u32,
    pub is_night: bool,
    pub pos: [i64; 2],
    pub tile: [i32; 2],
    pub sleeping: bool,
    pub dead: bool,
    pub death_cause: Option<String>,
    pub hunger: u32,
    pub thirst: u32,
    pub energy: u32,
    pub stamina: u32,
    pub attack_cooldown: u32,
    pub selected: usize,
    pub slots: [Option<BotItem>; 6],
    pub doors: BTreeMap<u16, DoorState>,
    pub containers: Vec<([i32; 2], Vec<BotItem>)>,
    pub zombies: Vec<BotZombie>,
}

impl Obs {
    pub fn from_json(v: &Value) -> anyhow::Result<Self> {
        let u = |val: &Value| val.as_u64().unwrap_or(0) as u32;
        let clock = v["clock"].as_u64().context("clock")? as u32;
        let day_ticks = v["config"]["day_ticks"].as_u64().context("day_ticks")? as u32;
        let pos = parse_pos(&v["player"]["pos"])?;
        let mut slots = [None; 6];
        for (slot, item) in slots.iter_mut().zip(
            v["inventory"]["slots"]
                .as_array()
                .map_or(&[][..], Vec::as_slice),
        ) {
            *slot = parse_item(item);
        }
        let doors = v["doors"]
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(k, val)| Some((k.parse::<u16>().ok()?, parse_door(val)?)))
            .collect();
        let containers = v["containers"]["entries"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|e| {
                let at = [
                    e["at"][0].as_i64().unwrap_or(0) as i32,
                    e["at"][1].as_i64().unwrap_or(0) as i32,
                ];
                let items = e["items"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(parse_item)
                    .collect();
                (at, items)
            })
            .collect();
        let zombies = v["zombies"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|z| parse_pos(&z["pos"]).ok())
            .map(|zpos| BotZombie {
                pos: zpos,
                tile: raw_to_tile(zpos),
            })
            .collect();
        Ok(Self {
            clock,
            day_ticks,
            is_night: clock % day_ticks.max(1) >= day_ticks.max(1).div_ceil(2),
            pos,
            tile: raw_to_tile(pos),
            sleeping: v["player"]["sleeping"].as_bool().unwrap_or(false),
            dead: v["player"]["dead"].as_bool().unwrap_or(false),
            death_cause: v["death_cause"].as_str().map(str::to_owned),
            hunger: u(&v["needs"]["hunger"]),
            thirst: u(&v["needs"]["thirst"]),
            energy: u(&v["needs"]["energy"]),
            stamina: u(&v["needs"]["stamina"]),
            attack_cooldown: u(&v["attack_cooldown"]),
            selected: u(&v["inventory"]["selected"]) as usize,
            slots,
            doors,
            containers,
            zombies,
        })
    }
}

pub struct NavGrid {
    pub layout: Layout,
    solid: [bool; 4096],
    opaque: [bool; 4096],
    openings: BTreeMap<u16, ([i32; 2], OpeningKind)>,
}

impl NavGrid {
    pub fn from_seed(seed: u32) -> Self {
        let town = layout(seed);
        let (mut solid, mut opaque, mut openings) = ([false; 4096], [false; 4096], BTreeMap::new());
        for house in &town.houses {
            let p = [
                house.rooms[1].min.x - 1,
                house.bounds.min.y + house.bounds.size[1] as i32 / 2,
            ];
            for y in house.bounds.min.y..house.bounds.min.y + house.bounds.size[1] as i32 {
                for x in house.bounds.min.x..house.bounds.min.x + house.bounds.size[0] as i32 {
                    let inside = [x, y] == p
                        || house
                            .rooms
                            .iter()
                            .any(|r| rect_has(r.min.x, r.min.y, r.size, [x, y]));
                    if !inside {
                        solid[idx([x, y])] = true;
                        opaque[idx([x, y])] = true;
                    }
                }
            }
            for op in house.doors.into_iter().chain(house.windows) {
                let at = [op.at.x, op.at.y];
                openings.insert(op.id, (at, op.kind));
                solid[idx(at)] = true;
                opaque[idx(at)] = op.kind == OpeningKind::Door;
            }
        }
        Self {
            layout: town,
            solid,
            opaque,
            openings,
        }
    }

    pub fn set_opening(&mut self, id: u16, state: DoorState) {
        if let Some(&(at, kind)) = self.openings.get(&id) {
            let (s, o) = match state {
                DoorState::Open | DoorState::Broken => (false, false),
                DoorState::Closed => (true, kind == OpeningKind::Door),
                DoorState::Barricaded(_) => (true, true),
            };
            self.solid[idx(at)] = s;
            self.opaque[idx(at)] = o;
        }
    }

    pub fn is_solid(&self, t: [i32; 2]) -> bool {
        in_bounds(t) && self.solid[idx(t)]
    }

    pub fn is_opaque(&self, t: [i32; 2]) -> bool {
        in_bounds(t) && self.opaque[idx(t)]
    }

    pub fn sync_doors(&mut self, doors: &BTreeMap<u16, DoorState>) {
        for (&id, &state) in doors {
            self.set_opening(id, state);
        }
    }

    pub fn bfs_next(
        &self,
        start: [i32; 2],
        goal: [i32; 2],
        avoid: &[[i32; 2]],
    ) -> Option<([i32; 2], u32)> {
        if start == goal {
            return Some((start, 0));
        }
        let mut blocked = [false; 4096];
        for &a in avoid {
            if in_bounds(a) && a != start && a != goal {
                blocked[idx(a)] = true;
            }
        }
        let (mut first, mut dist, mut q) =
            ([None::<[i32; 2]>; 4096], [u32::MAX; 4096], VecDeque::new());
        dist[idx(start)] = 0;
        q.push_back(start);
        while let Some(cur) = q.pop_front() {
            let d = dist[idx(cur)] + 1;
            for [dx, dy] in DIRS {
                let nxt = [cur[0] + dx, cur[1] + dy];
                if !in_bounds(nxt) {
                    continue;
                }
                let ni = idx(nxt);
                if dist[ni] != u32::MAX || self.solid[ni] || blocked[ni] {
                    continue;
                }
                let step = first[idx(cur)].unwrap_or(nxt);
                if nxt == goal {
                    return Some((step, d));
                }
                dist[ni] = d;
                first[ni] = Some(step);
                q.push_back(nxt);
            }
        }
        None
    }
}

pub(crate) fn rect_has(mx: i32, my: i32, size: [u32; 2], t: [i32; 2]) -> bool {
    t[0] >= mx && t[1] >= my && t[0] < mx + size[0] as i32 && t[1] < my + size[1] as i32
}

pub(crate) fn in_bounds(t: [i32; 2]) -> bool {
    (0..SIDE).contains(&t[0]) && (0..SIDE).contains(&t[1])
}

pub(crate) fn idx(t: [i32; 2]) -> usize {
    t[1] as usize * SIDE as usize + t[0] as usize
}

fn parse_pos(v: &Value) -> anyhow::Result<[i64; 2]> {
    let ax = |i: usize| -> anyhow::Result<i64> {
        Ok(v["chunk"][i].as_i64().context("chunk")? * CHUNK_RAW
            + v["local"][i].as_i64().context("local")?)
    };
    Ok([ax(0)?, ax(1)?])
}

fn raw_to_tile(p: [i64; 2]) -> [i32; 2] {
    p.map(|v| v.div_euclid(FX_ONE) as i32)
}

fn parse_door(v: &Value) -> Option<DoorState> {
    match v.as_str() {
        Some("Open") => Some(DoorState::Open),
        Some("Closed") => Some(DoorState::Closed),
        Some("Broken") => Some(DoorState::Broken),
        _ => v["Barricaded"]
            .as_u64()
            .map(|l| DoorState::Barricaded(l as u8)),
    }
}

fn parse_item(v: &Value) -> Option<BotItem> {
    match v.as_str() {
        Some("Food") => Some(BotItem::Food),
        Some("Water") => Some(BotItem::Water),
        Some("Torch") => Some(BotItem::Torch),
        Some("Furniture") => Some(BotItem::Furniture),
        _ => match v["Melee"].as_str() {
            Some("Knife") => Some(BotItem::Knife),
            Some("Bat") => Some(BotItem::Bat),
            Some("Crowbar") => Some(BotItem::Crowbar),
            _ => v["Gun"]["ammo"].as_u64().map(|a| BotItem::Gun(a as u8)),
        },
    }
}
