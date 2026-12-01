//! The simple bot: it walks the shortest path to the exit and steps back from a visible wanderer just ahead.

use crate::rules::{LanternState, lit};

/// The cell the bot moves to next from where the player is, or `None` to stay. It reads only the state, and sees a
/// wanderer only while the lantern lights it.
pub fn next_cell(s: &LanternState) -> Option<usize> {
    let at = s.player.at;
    let to_exit = s.maze.distances(&[s.exit]);
    let ahead = |c: usize| s.maze.exits(c).find(|&n| to_exit[n] + 1 == to_exit[c]);
    let next = ahead(at)?;
    let path = [Some(next), ahead(next)];
    let light = lit(s);
    let seen: Vec<usize> = s
        .wanderers
        .iter()
        .flat_map(|w| w.mover.cells())
        .filter(|&c| light[c])
        .collect();
    if !seen.iter().any(|c| path.contains(&Some(*c))) {
        return Some(next);
    }
    let away = s.maze.distances(&seen);
    s.maze
        .exits(at)
        .filter(|&n| away[n] > away[at])
        .max_by_key(|&n| away[n])
}
