//! Juice lab's fight: the same pads give the same round, a punch knocks a bot back and leaves the effects'
//! bookkeeping (trauma, sparks, a flash timer) behind, hit stop and slow motion change which ticks run only when the
//! round's rules ask for them, and the last knockout ends the round.

use linterna::prelude::*;
use samples::juice::arena::{Arena, BOT_HP, FLASH_TICKS, Pad, Rules};

const ALL: Rules = Rules {
    hit_stop: true,
    slow_motion: true,
};

/// The autopilot until the round is over or `limit` ticks, with every round hash.
fn fight(rules: Rules, seed: u32, limit: u32) -> (Arena, Vec<StateHash>) {
    let mut arena = Arena::new(rules, seed);
    let mut hashes = Vec::new();
    while !arena.over && arena.clock < limit {
        let pad = arena.autopilot();
        arena.step(pad);
        hashes.push(arena.round_hash());
    }
    (arena, hashes)
}

#[test]
fn pads_pack_into_one_byte_and_back() {
    for x in -1..=1 {
        for y in -1..=1 {
            for punch in [false, true] {
                let pad = Pad {
                    axis: [x, y],
                    punch,
                };
                assert_eq!(Pad::unpack(pad.pack()), pad);
            }
        }
    }
    let input = PlayerInput {
        axis: [1, -1],
        buttons: buttons::ACTION,
    };
    let pad = Pad::from_input(input);
    assert_eq!((pad.axis, pad.punch), ([1, -1], true));
}

#[test]
fn the_same_pads_give_the_same_round() {
    let (a, first) = fight(ALL, 7, 4000);
    let (b, second) = fight(ALL, 7, 4000);
    assert!(a.over, "the autopilot finishes a round: {a:?}");
    assert_eq!(a.standing(), 0);
    assert_eq!(first, second);
    let (_, other_seed) = fight(ALL, 8, 4000);
    assert_ne!(first, other_seed, "the seed places the bots");
    assert_eq!(b.hits, BOT_HP * 3, "every bot took exactly its hits");
}

#[test]
fn a_punch_knocks_a_bot_back_and_leaves_the_effects_bookkeeping() {
    let mut arena = Arena::new(Rules::default(), 1);
    arena.bots[0].pos = arena.player.pos + Vec2Fx::new(Fx::ONE, Fx::ZERO);
    arena.player.facing = Vec2Fx::new(Fx::ONE, Fx::ZERO);
    let before = arena.bots[0].pos;
    let punch = Pad {
        axis: [0, 0],
        punch: true,
    };
    let mut ticks = 0;
    while arena.hits == 0 {
        arena.step(punch);
        ticks += 1;
        assert!(ticks < 20, "the punch lands within its strike window");
    }
    let bot = arena.bots[0];
    assert_eq!(bot.hp, BOT_HP - 1);
    assert_eq!(bot.flash, FLASH_TICKS);
    assert!(
        bot.vel.x > Fx::ZERO,
        "knocked away from the player: {bot:?}"
    );
    arena.step(Pad::default());
    assert!(arena.bots[0].pos.x > before.x);
    assert!(arena.sparks.live() > 0, "the hit threw sparks");
    assert_ne!(
        arena.camera.view().center,
        WorldPos::from_units(Fx::ZERO, Fx::ZERO),
        "the hit shook the camera"
    );
    // Holding punch does not punch again.
    for _ in 0..40 {
        arena.step(punch);
    }
    assert_eq!(arena.hits, 1);
}

#[test]
fn hit_stop_freezes_the_fight_only_when_the_round_asks() {
    for hit_stop in [false, true] {
        let rules = Rules {
            hit_stop,
            slow_motion: false,
        };
        let mut arena = Arena::new(rules, 1);
        arena.bots[0].pos = arena.player.pos + Vec2Fx::new(Fx::ONE, Fx::ZERO);
        arena.player.facing = Vec2Fx::new(Fx::ONE, Fx::ZERO);
        arena.step(Pad {
            axis: [0, 0],
            punch: true,
        });
        while arena.hits == 0 {
            arena.step(Pad::default());
        }
        let at_hit = arena.bots[0].pos;
        arena.step(Pad::default());
        let frozen = arena.bots[0].pos == at_hit;
        assert_eq!(frozen, hit_stop, "hit stop {hit_stop}");
        assert_eq!(arena.time.hit_stop_left() > 0, hit_stop);
    }
}

#[test]
fn the_last_knockout_slows_time_and_ends_the_round() {
    for slow_motion in [false, true] {
        let rules = Rules {
            hit_stop: false,
            slow_motion,
        };
        let mut arena = Arena::new(rules, 3);
        let mut slowed = false;
        while !arena.over {
            let pad = arena.autopilot();
            arena.step(pad);
            slowed |= arena.time.slow_motion_left() > 0;
            assert!(arena.clock < 4000, "the round ends");
        }
        assert_eq!(slowed, slow_motion, "slow motion {slow_motion}");
        assert_eq!(arena.standing(), 0);
        let hash = arena.round_hash();
        arena.step(Pad::default());
        assert_eq!(arena.round_hash(), hash, "a finished round stands still");
    }
}
