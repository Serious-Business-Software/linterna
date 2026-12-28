//! DG-2a: the skill layer without accuracy (contract rule 6, tests 3, 4 and 6, and test 5's missed-press and hands
//! cases). Profiles here use 1000 ticks per second, so milliseconds are ticks.

use fixed::Rng;
use game::PlayerInput;
use goals::{CrankIntent, Hands, Intent, SkillProfile, Skilled, ms_to_ticks};

const RATE: u32 = 1000;

fn profile(reaction: [u32; 2], hesitation: u32, hold: u32, miss: u32) -> SkillProfile {
    SkillProfile {
        name: "test".into(),
        reaction_ms: reaction,
        hesitation_ms: hesitation,
        min_hold_ms: hold,
        aim_error_deg: 0,
        press_miss_per_mille: miss,
        hands: Hands::Both,
    }
}

fn intent(axis: [i8; 2], buttons: u16) -> Intent {
    Intent {
        player: PlayerInput { axis, buttons },
        aim: None,
        crank: CrankIntent::Turn(0),
    }
}

const IDLE: Intent = Intent {
    player: PlayerInput {
        axis: [0, 0],
        buttons: 0,
    },
    aim: None,
    crank: CrankIntent::Turn(0),
};

fn play_all(skilled: &mut Skilled, intents: &[Intent]) -> Vec<Intent> {
    intents
        .iter()
        .enumerate()
        .map(|(t, i)| skilled.play(t as u32, *i))
        .collect()
}

#[test]
fn milliseconds_round_up_to_ticks() {
    assert_eq!(ms_to_ticks(0, 60), 0);
    assert_eq!(ms_to_ticks(1, 60), 1);
    assert_eq!(ms_to_ticks(250, 60), 15);
    assert_eq!(ms_to_ticks(251, 60), 16);
    assert_eq!(ms_to_ticks(30, 50), 2);
    assert_eq!(ms_to_ticks(20, 50), 1);
    let ticks = profile([200, 300], 100, 50, 7).ticks(60);
    assert_eq!(ticks.reaction, [12, 18]);
    assert_eq!((ticks.hesitation, ticks.min_hold), (6, 3));
    assert_eq!(ticks.press_miss_per_mille, 7);
}

#[test]
fn perfect_profile_is_the_identity() {
    let mut skilled = Skilled::new(&SkillProfile::perfect(), 60, Rng::with_stream(3, 4));
    let mut source = Rng::new(11);
    for t in 0..10_000 {
        let x = source.range(-1, 2) as i8;
        let y = source.range(-1, 2) as i8;
        let buttons = (source.next_u32() & 0x3f) as u16;
        let aim = match source.below(3) {
            0 => None,
            _ => Some([
                source.range(-500, 500) as i16,
                source.range(-500, 500) as i16,
            ]),
        };
        let i = Intent {
            player: PlayerInput {
                axis: [x, y],
                buttons,
            },
            aim: aim.filter(|a| *a != [0, 0]),
            crank: CrankIntent::Turn(0),
        };
        assert_eq!(skilled.play(t, i), i, "tick {t}");
    }
    assert_eq!(skilled.rng().draws(), 0);
    assert_eq!(skilled.reaction(), 0);
}

#[test]
fn reaction_hesitation_and_hold() {
    let a = intent([1, 0], 0);
    let b = intent([0, 1], 1);
    // Reaction 2, hold 3: A from tick 0 is the candidate from tick 2, ready at max(2, 0 + 3) = 3; B from tick 5 is
    // the candidate at 7, ready at max(7, 3 + 3) = 7.
    let mut skilled = Skilled::new(&profile([2, 2], 0, 3, 0), RATE, Rng::with_stream(1, 4));
    let mut intents = vec![a; 5];
    intents.extend([b; 5]);
    let played = play_all(&mut skilled, &intents);
    assert_eq!(played, vec![IDLE, IDLE, IDLE, a, a, a, a, b, b, b]);
    assert_eq!(skilled.rng().draws(), 0);

    // A change cancelled before its ready tick never plays.
    let mut skilled = Skilled::new(&profile([0, 0], 0, 3, 0), RATE, Rng::with_stream(1, 4));
    let played = play_all(&mut skilled, &[a, IDLE, IDLE, IDLE, IDLE]);
    assert_eq!(played, vec![IDLE; 5]);
    assert_eq!(skilled.acceptances(), 0);

    // A change whose candidate changes again keeps its ready tick and plays the newer candidate.
    let mut skilled = Skilled::new(&profile([0, 0], 0, 3, 0), RATE, Rng::with_stream(1, 4));
    let played = play_all(&mut skilled, &[a, b, b, b, b]);
    assert_eq!(played, vec![IDLE, IDLE, IDLE, b, b]);
    assert_eq!(skilled.acceptances(), 1);

    // Holds: the first change waits for held_since (0) + 4; then B waits for 4 + 4 = 8.
    let mut skilled = Skilled::new(&profile([0, 0], 0, 4, 0), RATE, Rng::with_stream(1, 4));
    let mut intents = vec![a; 5];
    intents.extend([b; 6]);
    let played = play_all(&mut skilled, &intents);
    assert_eq!(&played[3..10], &[IDLE, a, a, a, a, b, b]);

    // Hesitation draws `h` from 0..=4 when a change becomes pending.
    let mut replica = Rng::with_stream(9, 4);
    let h = replica.below(5);
    let mut skilled = Skilled::new(&profile([0, 0], 4, 0, 0), RATE, Rng::with_stream(9, 4));
    let played = play_all(&mut skilled, &[a; 8]);
    let first = played.iter().position(|p| *p == a).unwrap() as u32;
    assert_eq!(first, h);
    assert_eq!(skilled.rng().draws(), 1);
}

#[test]
fn draws_follow_the_rule_order() {
    // R at the start, h when a change becomes pending, then one draw per newly pressed button, lowest bit first.
    let mut replica = Rng::with_stream(21, 4);
    let r = replica.below(5);
    let h = replica.below(4);
    let missed_low = replica.chance(500, 1000);
    let missed_high = replica.chance(500, 1000);
    let mut skilled = Skilled::new(&profile([0, 4], 3, 0, 500), RATE, Rng::with_stream(21, 4));
    assert_eq!(skilled.reaction(), r);
    assert_eq!(skilled.rng().draws(), 1);
    let press = intent([0, 0], 0b101);
    let played = play_all(&mut skilled, &[press; 20]);
    let at = played.iter().position(|p| *p != IDLE);
    let expected = 0b101 & !(u16::from(missed_low) | (u16::from(missed_high) << 2));
    assert_eq!(skilled.rng().draws(), 4);
    assert_eq!(played[19].player.buttons, expected);
    if expected != 0 {
        assert_eq!(at, Some((r + h) as usize));
    }
}

#[test]
fn a_held_intent_is_accepted_once_despite_misses() {
    let mut skilled = Skilled::new(&profile([0, 0], 0, 0, 900), RATE, Rng::with_stream(4, 4));
    let held = intent([1, 0], 0b11);
    let played = play_all(&mut skilled, &[held; 600]);
    assert_eq!(skilled.acceptances(), 1);
    assert!(played.windows(2).all(|w| w[0] == w[1]));
}

#[test]
fn missed_presses_stay_released_until_pressed_again() {
    let seed = (0..)
        .find(|&seed| {
            let mut r = Rng::with_stream(seed, 4);
            r.chance(500, 1000) && !r.chance(500, 1000)
        })
        .unwrap();
    let mut skilled = Skilled::new(&profile([0, 0], 0, 0, 500), RATE, Rng::with_stream(seed, 4));
    let press = intent([0, 0], 1);
    let played = play_all(
        &mut skilled,
        &[press, press, press, press, IDLE, press, press],
    );
    let buttons: Vec<u16> = played.iter().map(|p| p.player.buttons).collect();
    assert_eq!(buttons, vec![0, 0, 0, 0, 0, 1, 1]);

    // The miss rate over many presses is within 1 percentage point of the profile's.
    let mut skilled = Skilled::new(&profile([0, 0], 0, 0, 200), RATE, Rng::with_stream(5, 4));
    let (mut presses, mut missed) = (0, 0);
    for t in 0..40_000u32 {
        let i = if t % 2 == 0 { press } else { IDLE };
        let out = skilled.play(t, i);
        if t % 2 == 0 {
            presses += 1;
            missed += u32::from(out.player.buttons == 0);
        }
    }
    let per_mille = missed * 1000 / presses;
    assert!((190..=210).contains(&per_mille), "{per_mille}");
}

#[test]
fn hands_limit_what_is_played() {
    let mut one = profile([0, 0], 0, 0, 0);
    one.hands = Hands::One {
        buttons: 0b01,
        axis: false,
        one_at_a_time: false,
    };
    let mut skilled = Skilled::new(&one, RATE, Rng::with_stream(1, 4));
    let full = Intent {
        player: PlayerInput {
            axis: [1, 0],
            buttons: 0b11,
        },
        aim: Some([100, 0]),
        crank: CrankIntent::Turn(0),
    };
    assert_eq!(skilled.play(0, full), intent([0, 0], 0b01));

    one.hands = Hands::One {
        buttons: 0xffff,
        axis: true,
        one_at_a_time: true,
    };
    let mut skilled = Skilled::new(&one, RATE, Rng::with_stream(1, 4));
    let right = intent([1, 0], 0);
    let right_tap = intent([1, 0], 1);
    let played = play_all(&mut skilled, &[right, right_tap, right_tap, right, right]);
    assert_eq!(
        played,
        vec![right, intent([0, 0], 1), intent([0, 0], 1), right, right]
    );
    // Both parts changing at once keep the buttons.
    let mut skilled = Skilled::new(&one, RATE, Rng::with_stream(1, 4));
    assert_eq!(skilled.play(0, right_tap), intent([0, 0], 1));
    // Only the axis changing keeps the axis.
    assert_eq!(skilled.play(1, intent([-1, 0], 1)), intent([-1, 0], 0));
}

#[test]
fn skill_draws_never_change_the_bots_own_rng() {
    let run = |p: &SkillProfile| {
        let mut bot = Rng::with_stream(77, 0);
        let mut skilled = Skilled::new(p, 60, Rng::with_stream(77, 4));
        let mut seen = Vec::new();
        for t in 0..2000 {
            let draw = bot.next_u32();
            seen.push(draw);
            skilled.play(t, intent([(draw % 3) as i8 - 1, 0], (draw >> 8) as u16 & 3));
        }
        (seen, skilled.rng().draws())
    };
    let (perfect, perfect_draws) = run(&SkillProfile::perfect());
    let (clumsy, clumsy_draws) = run(&profile([150, 300], 200, 50, 100));
    assert_eq!(perfect, clumsy);
    assert_eq!(perfect_draws, 0);
    assert!(clumsy_draws > 0);
}
