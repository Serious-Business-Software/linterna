//! Knockabout's fight: punches land only in front at about the same depth during the move's active frames, heavy
//! punches hit harder and take longer, the brawlers move and hit differently, and the same pads give the same
//! round.

use linterna::prelude::*;
use samples::brawl::fight::{Act, Cue, Fight, MAX_HP, Pad, Rules};
use samples::brawl::roster::Brawler;

const RULES: Rules = Rules {
    hit_stop: false,
    slow_motion: false,
};

fn fight(a: Brawler, b: Brawler) -> Fight {
    Fight::new(RULES, 3, [a, b], [false, false])
}

fn jab() -> Pad {
    Pad {
        jab: true,
        ..Pad::default()
    }
}

fn heavy() -> Pad {
    Pad {
        heavy: true,
        ..Pad::default()
    }
}

/// Puts the two fighters `gap` apart along the floor, `depth` apart in depth, facing each other.
fn place(f: &mut Fight, gap: i32, depth: i32) {
    f.fighters[0].pos = Vec2Fx::new(Fx::from_int(-gap / 2), Fx::from_int(-90));
    f.fighters[1].pos = Vec2Fx::new(Fx::from_int(gap - gap / 2), Fx::from_int(-90 + depth));
}

/// Presses `pad` for fighter one once, then steps `ticks` idle ticks, collecting the cues.
fn press(f: &mut Fight, pad: Pad, ticks: u32) -> Vec<Cue> {
    let mut cues = Vec::new();
    f.step([pad, Pad::default()]);
    cues.extend(f.cues.iter().copied());
    for _ in 0..ticks {
        f.step([Pad::default(); 2]);
        cues.extend(f.cues.iter().copied());
    }
    cues
}

#[test]
fn pads_pack_into_a_byte_and_two_merge() {
    for byte in 0..64u8 {
        if byte & 3 < 3 && (byte >> 2) & 3 < 3 {
            assert_eq!(Pad::unpack(byte).pack(), byte, "{byte}");
        }
    }
    let left = Pad {
        axis: [-1, 0],
        ..jab()
    };
    let both = left.or(Pad {
        axis: [1, 1],
        ..heavy()
    });
    assert_eq!(both.axis, [0, 1]);
    assert!(both.jab && both.heavy);
}

#[test]
fn a_jab_lands_in_front_at_the_same_depth() {
    let mut f = fight(Brawler::Ember, Brawler::Ember);
    place(&mut f, 34, 0);
    let mut cues = press(&mut f, jab(), 8);
    assert!(f.puffs.iter().any(|p| !p.dust), "a spark");
    cues.extend(press(&mut f, Pad::default(), 12));
    let target = &f.fighters[1];
    assert_eq!(target.hp, MAX_HP - Brawler::Ember.stats().jab_damage);
    assert!(cues.contains(&Cue::Whoosh { heavy: false }), "{cues:?}");
    assert!(cues.contains(&Cue::Punch { heavy: false }), "{cues:?}");
    assert!(
        target.pos.x > Fx::from_int(17),
        "knocked back: {:?}",
        target.pos
    );
    assert!(f.puffs.is_empty(), "the spark is over");

    let mut deep = fight(Brawler::Ember, Brawler::Ember);
    place(&mut deep, 34, 14);
    press(&mut deep, jab(), 20);
    assert_eq!(deep.fighters[1].hp, MAX_HP, "too far apart in depth");

    let mut far = fight(Brawler::Ember, Brawler::Ember);
    place(&mut far, 70, 0);
    press(&mut far, jab(), 20);
    assert_eq!(far.fighters[1].hp, MAX_HP, "out of reach");
}

#[test]
fn a_hit_shows_on_the_target_and_holds_it() {
    let mut f = fight(Brawler::Pip, Brawler::Rook);
    place(&mut f, 32, 0);
    f.step([jab(), Pad::default()]);
    let active = f.fighters[0].active(false);
    for _ in 1..active.start {
        f.step([Pad::default(); 2]);
        assert_eq!(f.fighters[1].hp, MAX_HP, "not before the fist is out");
    }
    f.step([Pad::default(); 2]);
    let target = &f.fighters[1];
    assert_eq!(target.act, Act::Hit);
    assert!(target.flash > 0 && target.stun > 0);
    assert!(!target.right, "turned toward the punch");
    // Held in the hit: pushing right does nothing until the stun ends.
    let x = f.fighters[1].pos.x;
    let walk = Pad {
        axis: [1, 0],
        ..Pad::default()
    };
    for _ in 0..3 {
        f.step([Pad::default(), walk]);
    }
    assert!(
        f.fighters[1].pos.x - x < Fx::from_int(8),
        "only knockback moves it"
    );
}

#[test]
fn heavies_hit_harder_and_take_longer() {
    for b in Brawler::ALL {
        let mut a = fight(b, Brawler::Ember);
        place(&mut a, 34, 0);
        press(&mut a, heavy(), 40);
        let mut c = fight(b, Brawler::Ember);
        place(&mut c, 34, 0);
        press(&mut c, jab(), 40);
        assert!(a.fighters[1].hp < c.fighters[1].hp, "{b:?}");
        let f = &a.fighters[0];
        let (h, j) = (f.move_ticks(true), f.move_ticks(false));
        assert!(h.iter().sum::<u32>() > j.iter().sum::<u32>(), "{b:?}");
        assert!(f.active(true).start > f.active(false).start, "{b:?}");
    }
}

#[test]
fn the_brawlers_move_and_hit_differently() {
    let [rook, pip, ember, clank] = Brawler::ALL.map(|b| b.stats());
    assert!(rook.walk < ember.walk && ember.walk < pip.walk);
    assert!(rook.heavy_damage > ember.heavy_damage && ember.heavy_damage > pip.heavy_damage);
    assert!(rook.knock_taken < pip.knock_taken);
    assert!(
        clank.jab_tempo < 100 && clank.heavy_tempo > 100,
        "an odd rhythm"
    );

    let walked = |b: Brawler| {
        let mut f = fight(b, Brawler::Ember);
        f.fighters[1].pos.x = Fx::from_int(200);
        let start = f.fighters[0].pos.x;
        let mut still = 0;
        for _ in 0..60 {
            let x = f.fighters[0].pos.x;
            f.step([
                Pad {
                    axis: [1, 0],
                    ..Pad::default()
                },
                Pad::default(),
            ]);
            still += u32::from(f.fighters[0].pos.x == x);
        }
        (f.fighters[0].pos.x - start, still)
    };
    let (rook_x, _) = walked(Brawler::Rook);
    let (pip_x, pip_still) = walked(Brawler::Pip);
    let (_, clank_still) = walked(Brawler::Clank);
    assert!(
        pip_x > rook_x * Fx::from_int(3) / Fx::from_int(2),
        "{pip_x:?} {rook_x:?}"
    );
    assert_eq!(pip_still, 0);
    assert!(clank_still >= 15, "Clank walks stop and go: {clank_still}");
    let ticks = |b: Brawler| b.stats().heavy_tempo;
    assert!(ticks(Brawler::Rook) > ticks(Brawler::Pip));
}

#[test]
fn the_same_pads_give_the_same_round_and_hit_stop_freezes_it() {
    let script = |t: u32| -> [Pad; 2] {
        let a = Pad {
            axis: [1, (t / 40 % 3) as i8 - 1],
            jab: t % 23 < 2,
            heavy: t % 71 < 2,
        };
        let b = Pad {
            axis: [-1, 0],
            jab: t % 31 < 2,
            heavy: false,
        };
        [a, b]
    };
    let run = |rules: Rules| {
        let mut f = Fight::new(rules, 9, [Brawler::Pip, Brawler::Clank], [true, true]);
        let mut hashes = Vec::new();
        for t in 0..900 {
            f.step(script(t));
            hashes.push(f.round_hash());
        }
        (f, hashes)
    };
    let (a, ha) = run(RULES);
    let (_, hb) = run(RULES);
    assert_eq!(ha, hb);
    assert!(a.hits > 0, "the script lands punches");
    let stop = Rules {
        hit_stop: true,
        slow_motion: false,
    };
    let (c, _) = run(stop);
    assert!(
        c.time.updates() < a.time.updates(),
        "hit stop froze some ticks"
    );
}
