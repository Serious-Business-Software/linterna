//! Shared spatial, visibility, and input-building helpers for survival bots.

use agent::StepInputs;
use fixed::{Fx, WorldPos};
use game::{Inputs, MouseInput, PlayerInput, buttons, mouse_buttons};
use survival::DoorState;

use super::grid::{BotItem, FX_ONE, NavGrid, Obs, in_bounds, rect_has};

pub const DECISION_INTERVAL: u32 = 6;
pub const SLEEP_BATCH: u32 = 24;

pub struct Action {
    pub ticks: u32,
    pub inputs: StepInputs,
}

pub fn tile_center(t: [i32; 2]) -> [i64; 2] {
    [
        i64::from(t[0]) * FX_ONE + FX_ONE / 2,
        i64::from(t[1]) * FX_ONE + FX_ONE / 2,
    ]
}

pub fn dist_sq(a: [i64; 2], b: [i64; 2]) -> i128 {
    let (dx, dy) = (i128::from(a[0] - b[0]), i128::from(a[1] - b[1]));
    dx * dx + dy * dy
}

pub fn make_input(axis: [i8; 2], btns: u16, aim: [i64; 2], mbtn: u8, wheel: i16) -> Inputs {
    let mut inp = Inputs::default();
    inp.players[0] = PlayerInput {
        axis,
        buttons: btns,
    };
    inp.mouse = Some(MouseInput {
        pos: WorldPos::from_units(Fx(aim[0] as i32), Fx(aim[1] as i32)),
        buttons: mbtn,
        wheel,
    });
    inp
}

pub fn tap(first: Inputs, ticks: u32) -> Action {
    let mut list = vec![Inputs::default(); ticks.max(1) as usize];
    list[0] = first;
    Action {
        ticks: list.len() as u32,
        inputs: StepInputs::PerTick(list),
    }
}

pub fn hold(inp: Inputs, ticks: u32) -> Action {
    Action {
        ticks: ticks.max(1),
        inputs: StepInputs::Hold(inp),
    }
}

pub fn act_interact(aim: [i64; 2]) -> Action {
    tap(
        make_input([0, 0], buttons::INTERACT, aim, 0, 0),
        DECISION_INTERVAL,
    )
}

pub fn act_barricade(aim: [i64; 2]) -> Action {
    hold(
        make_input([0, 0], buttons::INTERACT, aim, 0, 0),
        DECISION_INTERVAL * 2,
    )
}

pub fn act_attack(aim: [i64; 2]) -> Action {
    tap(
        make_input([0, 0], 0, aim, mouse_buttons::LEFT, 0),
        DECISION_INTERVAL,
    )
}

pub fn act_sleep() -> Action {
    tap(
        make_input([0, 0], buttons::SLEEP, [0, 0], 0, 0),
        DECISION_INTERVAL,
    )
}

pub fn act_select(cur: usize, want: usize) -> Action {
    let delta = (want as i16 - cur as i16).rem_euclid(6);
    tap(make_input([0, 0], 0, [0, 0], 0, delta), 2)
}

pub fn los(grid: &NavGrid, a: [i32; 2], b: [i32; 2], max_dist: i32, check_solid: bool) -> bool {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    if dx * dx + dy * dy > max_dist * max_dist {
        return false;
    }
    let ((sx, sy), (adx, ady)) = ((dx.signum(), dy.signum()), (dx.abs(), dy.abs()));
    let (mut x, mut y, mut err) = (a[0], a[1], adx - ady);
    while [x, y] != b {
        let e2 = err * 2;
        if e2 > -ady {
            err -= ady;
            x += sx;
        }
        if e2 < adx {
            err += adx;
            y += sy;
        }
        if [x, y] == b {
            break;
        }
        if !in_bounds([x, y])
            || (if check_solid {
                grid.is_solid([x, y])
            } else {
                grid.is_opaque([x, y])
            })
        {
            return false;
        }
    }
    true
}

pub fn house_of(grid: &NavGrid, t: [i32; 2]) -> Option<usize> {
    grid.layout.houses.iter().position(|h| {
        let p = [
            h.rooms[1].min.x - 1,
            h.bounds.min.y + h.bounds.size[1] as i32 / 2,
        ];
        t == p
            || h.rooms
                .iter()
                .any(|r| rect_has(r.min.x, r.min.y, r.size, t))
    })
}

pub fn door_of(grid: &NavGrid, h: usize) -> (u16, [i32; 2]) {
    let d = grid.layout.houses[h].doors[0];
    (d.id, [d.at.x, d.at.y])
}

pub fn visible_zombies(grid: &NavGrid, obs: &Obs) -> Vec<usize> {
    let r = if obs.is_night { 6 } else { 14 };
    obs.zombies
        .iter()
        .enumerate()
        .filter(|(_, z)| los(grid, obs.tile, z.tile, r, false))
        .map(|(i, _)| i)
        .collect()
}

pub fn find_slot(obs: &Obs, pred: impl Fn(BotItem) -> bool) -> Option<usize> {
    obs.slots.iter().position(|s| s.is_some_and(&pred))
}

pub fn best_melee_slot(obs: &Obs) -> Option<usize> {
    find_slot(obs, |i| i == BotItem::Crowbar)
        .or_else(|| find_slot(obs, |i| i == BotItem::Bat))
        .or_else(|| find_slot(obs, |i| i == BotItem::Knife))
        .or_else(|| obs.slots.iter().position(Option::is_none))
}

pub fn steer(obs: &Obs, next: [i32; 2], run: bool, aim: [i64; 2]) -> Action {
    let cc = tile_center(obs.tile);
    let align = |err: i64, axis: [i8; 2]| {
        let ticks = ((err.abs() + 2_184) / 4_369).clamp(1, i64::from(DECISION_INTERVAL)) as u32;
        hold(make_input(axis, 0, aim, 0, 0), ticks)
    };
    if next[0] != obs.tile[0] && (obs.pos[1] - cc[1]).abs() > 12_000 {
        return align(cc[1] - obs.pos[1], [0, (cc[1] - obs.pos[1]).signum() as i8]);
    }
    if next[1] != obs.tile[1] && (obs.pos[0] - cc[0]).abs() > 12_000 {
        return align(cc[0] - obs.pos[0], [(cc[0] - obs.pos[0]).signum() as i8, 0]);
    }
    if next == obs.tile {
        let (dx, dy) = (cc[0] - obs.pos[0], cc[1] - obs.pos[1]);
        if dx.abs() > 8_000 {
            return align(dx, [dx.signum() as i8, 0]);
        }
        if dy.abs() > 8_000 {
            return align(dy, [0, dy.signum() as i8]);
        }
        return hold(make_input([0, 0], 0, aim, 0, 0), DECISION_INTERVAL);
    }
    let axis = [
        (next[0] - obs.tile[0]).signum() as i8,
        (next[1] - obs.tile[1]).signum() as i8,
    ];
    hold(
        make_input(axis, if run { buttons::RUN } else { 0 }, aim, 0, 0),
        DECISION_INTERVAL,
    )
}

pub fn move_to(grid: &NavGrid, obs: &Obs, goal: [i32; 2], run: bool, avoid: &[[i32; 2]]) -> Action {
    let (cur_h, goal_h) = (house_of(grid, obs.tile), house_of(grid, goal));
    let reach = (FX_ONE * 13 / 10).pow(2) as i128;
    if let Some(h) = cur_h
        && goal_h != Some(h)
    {
        let (did, dat) = door_of(grid, h);
        if obs.doors.get(&did) == Some(&DoorState::Closed) {
            let inside = [dat[0], dat[1] - 1];
            if obs.tile == inside && dist_sq(obs.pos, tile_center(dat)) <= reach {
                return act_interact(tile_center(dat));
            }
            if let Some((nxt, _)) = grid.bfs_next(obs.tile, inside, &[]) {
                return steer(obs, nxt, run, tile_center(dat));
            }
        }
    }
    if let Some(h) = goal_h
        && cur_h != Some(h)
    {
        let (did, dat) = door_of(grid, h);
        if obs.doors.get(&did) == Some(&DoorState::Closed) {
            let outside = [dat[0], dat[1] + 1];
            if obs.tile == outside && dist_sq(obs.pos, tile_center(dat)) <= reach {
                return act_interact(tile_center(dat));
            }
            if let Some((nxt, _)) = grid
                .bfs_next(obs.tile, outside, avoid)
                .or_else(|| grid.bfs_next(obs.tile, outside, &[]))
            {
                return steer(obs, nxt, run, tile_center(dat));
            }
        }
    }
    if let Some((nxt, _)) = grid
        .bfs_next(obs.tile, goal, avoid)
        .or_else(|| grid.bfs_next(obs.tile, goal, &[]))
    {
        return steer(obs, nxt, run, tile_center(goal));
    }
    hold(Inputs::default(), DECISION_INTERVAL)
}
