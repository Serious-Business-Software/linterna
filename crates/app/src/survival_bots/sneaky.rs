//! Sneaky bot policy: walks quietly, closes doors, avoids zombies, barricades before dusk, sleeps.

use game::Inputs;
use survival::DoorState;

use super::actions::{
    Action, DECISION_INTERVAL, SLEEP_BATCH, act_attack, act_barricade, act_interact, act_select,
    act_sleep, best_melee_slot, dist_sq, door_of, find_slot, hold, house_of, los, move_to, steer,
    tile_center, visible_zombies,
};
use super::grid::{BotItem, FX_ONE, NavGrid, Obs};

#[derive(Default)]
pub struct SneakyMem {
    pub shelter: Option<usize>,
}

pub fn decide(grid: &NavGrid, obs: &Obs, mem: &mut SneakyMem, loot_until_full: bool) -> Action {
    if obs.sleeping {
        return hold(Inputs::default(), SLEEP_BATCH);
    }
    let vis = visible_zombies(grid, obs);
    let cur_h = house_of(grid, obs.tile);
    if let Some(act) = melee_if_cornered(grid, obs, &vis) {
        return act;
    }
    if let Some(act) = consume_if_needed(grid, obs) {
        return act;
    }
    let avoid = danger_tiles(obs, &vis);
    let locked_in = cur_h.is_some_and(|h| {
        let (did, _) = door_of(grid, h);
        matches!(obs.doors.get(&did), Some(DoorState::Barricaded(_)))
    });
    let phase = obs.clock % obs.day_ticks.max(1);
    let day_half = obs.day_ticks.div_ceil(2);
    let has_furn = find_slot(obs, |i| i == BotItem::Furniture).is_some();
    let has_supply = find_slot(obs, |i| matches!(i, BotItem::Food | BotItem::Water)).is_some();
    let full = obs.slots.iter().all(Option::is_some);
    let shelter_time = locked_in
        || if loot_until_full {
            full || obs.energy <= 20
        } else {
            obs.is_night
                || phase >= day_half * 3 / 4
                || obs.energy <= 35
                || (has_furn && has_supply)
        };
    if !shelter_time
        && !full
        && let Some(target) = nearest_container(grid, obs, &vis)
    {
        if let Some(act) = close_passed_door(grid, obs, cur_h, house_of(grid, target), &vis) {
            return act;
        }
        if dist_sq(obs.pos, tile_center(target)) <= (FX_ONE * 11 / 10).pow(2) as i128 {
            return act_interact(tile_center(target));
        }
        return move_to(grid, obs, target, false, &avoid);
    }
    let sh = pick_shelter(grid, obs, mem, cur_h);
    let (did, dat) = door_of(grid, sh);
    if cur_h != Some(sh) {
        if let Some(act) = close_passed_door(grid, obs, cur_h, Some(sh), &vis) {
            return act;
        }
        return move_to(grid, obs, [dat[0], dat[1] - 1], false, &avoid);
    }
    let door_state = obs.doors.get(&did).copied().unwrap_or(DoorState::Closed);
    let inside_door = [dat[0], dat[1] - 1];
    let reach = (FX_ONE * 13 / 10).pow(2) as i128;
    if door_state == DoorState::Open && !obs.zombies.iter().any(|z| z.tile == dat) {
        let clear = (obs.pos[1] - tile_center(dat)[1]).abs() >= 52_000;
        return if obs.tile == inside_door && clear && dist_sq(obs.pos, tile_center(dat)) <= reach {
            act_interact(tile_center(dat))
        } else if obs.tile == inside_door {
            steer(obs, inside_door, false, tile_center(dat))
        } else {
            move_to(grid, obs, inside_door, false, &[])
        };
    }
    if !loot_until_full && !matches!(door_state, DoorState::Barricaded(_)) {
        if let Some(slot) = find_slot(obs, |i| i == BotItem::Furniture) {
            if obs.selected != slot {
                return act_select(obs.selected, slot);
            }
            return if obs.tile == inside_door && dist_sq(obs.pos, tile_center(dat)) <= reach {
                act_barricade(tile_center(dat))
            } else if obs.tile == inside_door {
                steer(obs, inside_door, false, tile_center(dat))
            } else {
                move_to(grid, obs, inside_door, false, &[])
            };
        }
        let furn_c = grid.layout.houses[sh].containers[1];
        let fc = [furn_c.x, furn_c.y];
        if !full
            && obs
                .containers
                .iter()
                .any(|(at, it)| *at == fc && it.contains(&BotItem::Furniture))
        {
            return if dist_sq(obs.pos, tile_center(fc)) <= (FX_ONE * 11 / 10).pow(2) as i128 {
                act_interact(tile_center(fc))
            } else {
                move_to(grid, obs, fc, false, &[])
            };
        }
    }
    let r = grid.layout.houses[sh].rooms[1];
    let hide = [r.min.x + 1, r.min.y + r.size[1] as i32 - 2];
    if obs.tile != hide {
        return move_to(grid, obs, hide, false, &[]);
    }
    if (obs.is_night && obs.energy <= 70) || obs.energy <= 35 {
        return act_sleep();
    }
    hold(Inputs::default(), DECISION_INTERVAL)
}

fn melee_if_cornered(grid: &NavGrid, obs: &Obs, vis: &[usize]) -> Option<Action> {
    let reach = (FX_ONE * 3 / 2).pow(2) as i128;
    let threat = vis
        .iter()
        .map(|&i| obs.zombies[i])
        .filter(|z| dist_sq(obs.pos, z.pos) <= reach && los(grid, obs.tile, z.tile, 3, true))
        .min_by_key(|z| dist_sq(obs.pos, z.pos))?;
    if matches!(obs.slots[obs.selected], Some(BotItem::Gun(_)))
        && let Some(slot) = best_melee_slot(obs)
    {
        return Some(act_select(obs.selected, slot));
    }
    if obs.attack_cooldown == 0 && obs.stamina >= 24 {
        return Some(act_attack(threat.pos));
    }
    None
}

fn consume_if_needed(grid: &NavGrid, obs: &Obs) -> Option<Action> {
    let near_door = grid.layout.houses.iter().any(|h| {
        dist_sq(obs.pos, tile_center([h.doors[0].at.x, h.doors[0].at.y]))
            <= (FX_ONE * 2).pow(2) as i128
    });
    if near_door {
        return None;
    }
    let slot = if obs.hunger <= 55 {
        find_slot(obs, |i| i == BotItem::Food)
    } else if obs.thirst <= 55 {
        find_slot(obs, |i| i == BotItem::Water)
    } else {
        None
    }?;
    Some(if obs.selected != slot {
        act_select(obs.selected, slot)
    } else {
        act_interact(obs.pos)
    })
}

fn close_passed_door(
    grid: &NavGrid,
    obs: &Obs,
    cur_h: Option<usize>,
    goal_h: Option<usize>,
    vis: &[usize],
) -> Option<Action> {
    let reach = (FX_ONE * 13 / 10).pow(2) as i128;
    if let Some(h) = cur_h
        && goal_h == Some(h)
    {
        let (did, dat) = door_of(grid, h);
        let clear = (obs.pos[1] - tile_center(dat)[1]).abs() >= 52_000;
        if obs.doors.get(&did) == Some(&DoorState::Open)
            && obs.tile == [dat[0], dat[1] - 1]
            && clear
            && dist_sq(obs.pos, tile_center(dat)) <= reach
            && !obs.zombies.iter().any(|z| z.tile == dat)
        {
            return Some(act_interact(tile_center(dat)));
        }
    }
    if cur_h.is_none() && vis.is_empty() {
        for h in 0..grid.layout.houses.len() {
            let (did, dat) = door_of(grid, h);
            let clear = (obs.pos[1] - tile_center(dat)[1]).abs() >= 52_000;
            if goal_h != Some(h)
                && obs.doors.get(&did) == Some(&DoorState::Open)
                && obs.tile == [dat[0], dat[1] + 1]
                && clear
                && dist_sq(obs.pos, tile_center(dat)) <= reach
            {
                return Some(act_interact(tile_center(dat)));
            }
        }
    }
    None
}

fn danger_tiles(obs: &Obs, vis: &[usize]) -> Vec<[i32; 2]> {
    let mut out = Vec::new();
    for &i in vis {
        let t = obs.zombies[i].tile;
        for d in [[0, 0], [1, 0], [-1, 0], [0, 1], [0, -1]] {
            out.push([t[0] + d[0], t[1] + d[1]]);
        }
    }
    out
}

fn nearest_container(grid: &NavGrid, obs: &Obs, vis: &[usize]) -> Option<[i32; 2]> {
    obs.containers
        .iter()
        .filter(|(at, items)| {
            !items.is_empty()
                && !vis.iter().any(|&i| {
                    (obs.zombies[i].tile[0] - at[0]).abs() + (obs.zombies[i].tile[1] - at[1]).abs()
                        <= 4
                })
        })
        .min_by_key(|(at, _)| {
            let h_pen = i32::from(house_of(grid, *at) != house_of(grid, obs.tile)) * 8;
            (obs.tile[0] - at[0]).abs() + (obs.tile[1] - at[1]).abs() + h_pen
        })
        .map(|(at, _)| *at)
}

fn pick_shelter(grid: &NavGrid, obs: &Obs, mem: &mut SneakyMem, cur_h: Option<usize>) -> usize {
    let intact = |h: usize| {
        grid.layout.houses[h]
            .doors
            .into_iter()
            .chain(grid.layout.houses[h].windows)
            .all(|op| obs.doors.get(&op.id) != Some(&DoorState::Broken))
    };
    if let Some(h) = mem.shelter.filter(|&h| intact(h)) {
        return h;
    }
    let chosen = cur_h
        .filter(|&h| intact(h))
        .or_else(|| {
            (0..grid.layout.houses.len())
                .filter(|&h| intact(h))
                .min_by_key(|&h| {
                    let (_, d) = door_of(grid, h);
                    (obs.tile[0] - d[0]).abs() + (obs.tile[1] - d[1]).abs()
                })
        })
        .unwrap_or(0);
    mem.shelter = Some(chosen);
    chosen
}
