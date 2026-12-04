//! Careless bot policy: runs everywhere, leaves doors open, fights everything, shoots in range.

use game::Inputs;
use survival::GUN_RANGE;

use super::actions::{
    Action, DECISION_INTERVAL, SLEEP_BATCH, act_attack, act_interact, act_select, act_sleep,
    best_melee_slot, dist_sq, find_slot, hold, los, move_to, tile_center,
};
use super::grid::{BotItem, FX_ONE, NavGrid, Obs};

pub fn decide(grid: &NavGrid, obs: &Obs) -> Action {
    if obs.sleeping {
        let danger = obs
            .zombies
            .iter()
            .any(|z| (z.tile[0] - obs.tile[0]).abs() + (z.tile[1] - obs.tile[1]).abs() <= 10);
        return if danger {
            act_sleep()
        } else {
            hold(Inputs::default(), SLEEP_BATCH)
        };
    }

    // Fire gun at any zombie in range with clear line of fire.
    if let Some(gun_slot) = find_slot(obs, |i| matches!(i, BotItem::Gun(a) if a > 0)) {
        let shootable = obs
            .zombies
            .iter()
            .filter(|z| los(grid, obs.tile, z.tile, GUN_RANGE, true))
            .min_by_key(|z| dist_sq(obs.pos, z.pos));
        if let Some(target) = shootable {
            if obs.selected != gun_slot {
                return act_select(obs.selected, gun_slot);
            }
            if obs.attack_cooldown == 0 {
                return act_attack(target.pos);
            }
            return hold(Inputs::default(), DECISION_INTERVAL);
        }
    }

    // Melee any zombie within striking reach.
    let reach = (FX_ONE * 3 / 2).pow(2) as i128;
    let in_melee = obs
        .zombies
        .iter()
        .filter(|z| dist_sq(obs.pos, z.pos) <= reach && los(grid, obs.tile, z.tile, 3, true))
        .min_by_key(|z| dist_sq(obs.pos, z.pos));
    if let Some(target) = in_melee {
        if matches!(obs.slots[obs.selected], Some(BotItem::Gun(_)))
            && let Some(slot) = best_melee_slot(obs)
        {
            return act_select(obs.selected, slot);
        }
        if obs.attack_cooldown == 0 && obs.stamina >= 24 {
            return act_attack(target.pos);
        }
    }

    // Seek the neighbourhood gun first if not yet holding one and inventory has space.
    let has_gun = find_slot(obs, |i| matches!(i, BotItem::Gun(a) if a > 0)).is_some();
    let full = obs.slots.iter().all(Option::is_some);
    if !has_gun
        && !full
        && let Some((at, _)) = obs
            .containers
            .iter()
            .find(|(_, items)| items.iter().any(|i| matches!(i, BotItem::Gun(a) if *a > 0)))
    {
        if dist_sq(obs.pos, tile_center(*at)) <= (FX_ONE * 11 / 10).pow(2) as i128 {
            return act_interact(tile_center(*at));
        }
        return move_to(grid, obs, *at, true, &[]);
    }

    // Charge the nearest zombie anywhere in the neighbourhood, sprinting all the way.
    if let Some(target) = obs.zombies.iter().min_by_key(|z| dist_sq(obs.pos, z.pos)) {
        return move_to(grid, obs, target.tile, true, &[]);
    }

    // Otherwise sprint to loot nearby containers for weapons.
    if !full
        && let Some((at, _)) = obs
            .containers
            .iter()
            .filter(|(_, items)| !items.is_empty())
            .min_by_key(|(at, _)| (obs.tile[0] - at[0]).abs() + (obs.tile[1] - at[1]).abs())
    {
        if dist_sq(obs.pos, tile_center(*at)) <= (FX_ONE * 11 / 10).pow(2) as i128 {
            return act_interact(tile_center(*at));
        }
        return move_to(grid, obs, *at, true, &[]);
    }

    hold(Inputs::default(), DECISION_INTERVAL)
}
