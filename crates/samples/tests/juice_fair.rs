//! Juice lab's bots fight fair: one swings at a time, a shoved player is guarded before the next shove, a player
//! standing in a corner is free to act most of the time and is not pinned there, and the autopilot wins every round.

use linterna::prelude::*;
use samples::juice::arena::{Arena, GUARD, HALF_H, HALF_W, Pad, RADIUS, Rules};

const ALL: Rules = Rules {
    hit_stop: true,
    slow_motion: true,
};

#[test]
fn one_bot_swings_at_a_time_and_shoves_are_spaced_by_the_guard() {
    for seed in 1..6 {
        let mut arena = Arena::new(Rules::default(), seed);
        let mut last_shove: Option<u32> = None;
        while arena.clock < 1500 {
            let shoves = arena.shoves;
            arena.step(Pad::default());
            let swinging = arena.bots.iter().filter(|b| b.punch > 0).count();
            assert!(swinging <= 1, "seed {seed}: {swinging} bots swing at once");
            if arena.shoves > shoves {
                if let Some(at) = last_shove {
                    let gap = arena.clock - at;
                    assert!(gap >= GUARD, "seed {seed}: shoves {gap} ticks apart");
                }
                last_shove = Some(arena.clock);
            }
        }
        assert!(arena.shoves >= 3, "seed {seed}: the bots do swing");
    }
}

#[test]
fn a_player_in_a_corner_is_free_most_of_the_time_and_not_pinned() {
    for seed in 1..6 {
        let mut arena = Arena::new(Rules::default(), seed);
        let corner = Vec2Fx::new(HALF_W - RADIUS, HALF_H - RADIUS);
        arena.player.pos = corner;
        let (mut free, mut away) = (0, 0);
        for _ in 0..1200 {
            arena.step(Pad::default());
            free += u32::from(arena.player.stun == 0);
            away += u32::from((arena.player.pos - corner).length() > Fx::ONE);
        }
        assert!(free >= 1080, "seed {seed}: free on {free} of 1200 ticks");
        assert!(
            away > 0,
            "seed {seed}: shoves push the player out of the corner"
        );
    }
}

#[test]
fn the_autopilot_wins_every_round() {
    for seed in 1..11 {
        let mut arena = Arena::new(ALL, seed);
        while !arena.over {
            let pad = arena.autopilot();
            arena.step(pad);
            assert!(arena.clock < 4000, "seed {seed}: no win in 4000 ticks");
        }
        assert_eq!(arena.standing(), 0, "seed {seed}");
    }
}
