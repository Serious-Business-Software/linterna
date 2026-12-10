//! Knockabout's CPU: two CPUs fight a round to its end the same way twice, every heavy it throws comes after it
//! stands still for a beat, it backs off a player it has hit in a corner, it beats a player who does nothing, and a
//! sharper fighter beats it.

use linterna::prelude::*;
use samples::brawl::cpu::{Cpu, Level};
use samples::brawl::fight::{Act, EDGE, Fight, Pad, Rules};
use samples::brawl::roster::Brawler;

const RULES: Rules = Rules {
    hit_stop: true,
    slow_motion: true,
};

/// Plays a round between two CPUs (or a CPU and an idle player when `idle`), returning the fight and every tick's pads.
fn round(
    seed: u32,
    brawlers: [Brawler; 2],
    levels: [Level; 2],
    idle: bool,
) -> (Fight, Vec<[Pad; 2]>) {
    let mut fight = Fight::new(RULES, seed, brawlers, [true, true]);
    let mut cpus = [Cpu::new(0, levels[0]), Cpu::new(1, levels[1])];
    let mut pads = Vec::new();
    while !fight.over {
        let mut pad = [cpus[0].think(&fight), cpus[1].think(&fight)];
        if idle {
            pad[0] = Pad::default();
        }
        fight.step(pad);
        pads.push(pad);
        assert!(pads.len() < 6000, "the round never ended");
    }
    (fight, pads)
}

#[test]
fn two_cpus_fight_a_round_to_its_end_the_same_way_twice() {
    let normal = [Level::NORMAL; 2];
    let (a, pads) = round(4, [Brawler::Ember, Brawler::Clank], normal, false);
    let (b, _) = round(4, [Brawler::Ember, Brawler::Clank], normal, false);
    assert_eq!(a.round_hash(), b.round_hash());
    assert!(a.outcome.is_some());
    assert!(a.fighters.iter().all(|f| f.hp < 100), "both landed punches");
    // The recorded pads play the round again without the CPUs.
    let mut again = Fight::new(RULES, 4, [Brawler::Ember, Brawler::Clank], [true, true]);
    for pad in &pads {
        again.step(*pad);
    }
    assert_eq!(again.round_hash(), a.round_hash());
}

#[test]
fn every_heavy_comes_after_a_beat_standing_still() {
    let mut heavies = 0;
    for seed in 0..4 {
        let (_, pads) = round(
            seed,
            [Brawler::Pip, Brawler::Rook],
            [Level::NORMAL; 2],
            false,
        );
        for (t, pad) in pads.iter().enumerate() {
            for side in 0..2 {
                if pad[side].heavy && (t == 0 || !pads[t - 1][side].heavy) {
                    heavies += 1;
                    let before = &pads[t.saturating_sub(7)..t];
                    assert!(
                        before.iter().all(|p| p[side] == Pad::default()),
                        "seed {seed} tick {t}: {before:?}"
                    );
                }
            }
        }
    }
    assert!(heavies >= 4, "{heavies} heavies");
}

#[test]
fn it_backs_off_a_player_it_has_hit_in_a_corner() {
    let mut fight = Fight::new(RULES, 2, [Brawler::Ember, Brawler::Ember], [false, false]);
    fight.fighters[0].pos = Vec2Fx::new(-EDGE, Fx::from_int(-90));
    fight.fighters[1].pos = Vec2Fx::new(-EDGE + Fx::from_int(60), Fx::from_int(-90));
    let mut cpu = Cpu::new(1, Level::NORMAL);
    let (mut apart, mut longest) = (0, 0);
    for _ in 0..900 {
        let pad = cpu.think(&fight);
        fight.fighters[0].pos.x = -EDGE;
        fight.step([Pad::default(), pad]);
        let gap = fight.fighters[1].pos.x - fight.fighters[0].pos.x;
        apart = if gap > Fx::from_int(70) { apart + 1 } else { 0 };
        longest = longest.max(apart);
        if fight.outcome.is_some() {
            break;
        }
    }
    assert!(longest >= 40, "never gave room: {longest}");
}

#[test]
fn it_beats_a_player_who_does_nothing() {
    for (seed, brawler) in Brawler::ALL.into_iter().enumerate() {
        let (fight, _) = round(
            seed as u32,
            [Brawler::Ember, brawler],
            [Level::NORMAL; 2],
            true,
        );
        let outcome = fight.outcome.unwrap();
        assert_eq!(outcome.winner, Some(1), "{brawler:?}");
        assert!(outcome.ko, "{brawler:?}");
        assert_eq!(fight.fighters[0].act, Act::Ko);
    }
}

#[test]
fn a_sharper_fighter_beats_it() {
    let mut sharp = 0;
    let mut rounds = 0;
    for seed in 0..6 {
        for brawler in Brawler::ALL {
            let levels = [Level::SHARP, Level::NORMAL];
            let (fight, _) = round(seed, [brawler, brawler], levels, false);
            rounds += 1;
            sharp += u32::from(fight.outcome.unwrap().winner == Some(0));
        }
    }
    assert!(
        sharp * 3 >= rounds * 2,
        "the sharper fighter won {sharp} of {rounds}"
    );
}
