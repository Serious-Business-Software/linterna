//! Knockabout on screen: every screen says what it should (the title's choices and keys, the four brawlers to
//! choose from, both names and the clock in a fight, the winner and their line), and a headless capture of a fight
//! frame with a hit spark shows both fighters on the stage and the health bars.

use linterna::prelude::*;
use linterna::screenshot::{RgbaImage, Screenshots};
use samples::brawl::flow::{Phase, Screen};
use samples::brawl::hud::{KEYS, lines, quote};
use samples::brawl::roster::Brawler;
use samples::brawl::{DEFAULT, Knockabout};

fn step(s: &mut Session<Knockabout>, buttons: u16, axis: [i8; 2]) {
    let mut held = Inputs::default();
    held.players[0].buttons = buttons;
    held.players[0].axis = axis;
    s.step(&held);
    s.step(&Inputs::default());
}

fn until(s: &mut Session<Knockabout>, done: impl Fn(&Session<Knockabout>) -> bool) {
    for _ in 0..60 * 60 * 6 {
        if done(s) {
            return;
        }
        s.step(&Inputs::default());
    }
    panic!("never got there");
}

/// One player as Ember against the CPU, standing still, up to the first fight tick.
fn ember_against_the_cpu() -> Session<Knockabout> {
    let mut s = Session::<Knockabout>::new(DEFAULT, 9, 60).unwrap();
    step(&mut s, buttons::START, [0, 0]);
    step(&mut s, 0, [1, 0]);
    step(&mut s, 0, [1, 0]);
    step(&mut s, buttons::ACTION, [0, 0]);
    until(&mut s, |s| s.state().screen == Screen::Stages);
    step(&mut s, buttons::ACTION, [0, 0]);
    until(&mut s, |s| {
        s.state()
            .game
            .as_ref()
            .is_some_and(|m| m.phase == Phase::Fighting)
    });
    s
}

#[test]
fn every_screen_says_what_it_should() {
    let mut s = Session::<Knockabout>::new(DEFAULT, 9, 60).unwrap();
    s.step(&Inputs::default());
    let title = lines(s.state());
    assert!(
        title.contains(&"> 1 PLAYER VS CPU <".to_string()),
        "{title:?}"
    );
    assert!(
        title.contains(&"2 PLAYERS".to_string()) && title.contains(&KEYS.to_string()),
        "{title:?}"
    );
    assert!(
        title.contains(&"5 Particles".to_string()),
        "the switches show on the title: {title:?}"
    );
    step(&mut s, buttons::START, [0, 0]);
    let select = lines(s.state());
    assert_eq!(select[0], "CHOOSE YOUR BRAWLER");
    for b in Brawler::ALL {
        assert!(select.contains(&b.name().to_string()), "{select:?}");
    }
    let mut s = ember_against_the_cpu();
    let fight = lines(s.state());
    let cpu = s.state().game.as_ref().unwrap().brawlers[1];
    for want in ["EMBER", "P1", "CPU", cpu.name(), "60", "FIGHT!"] {
        assert!(fight.contains(&want.to_string()), "{want} in {fight:?}");
    }
    assert!(
        !fight.contains(&"5 Particles".to_string()),
        "the switches stay out of the fight: {fight:?}"
    );
    until(&mut s, |s| s.state().screen == Screen::Victory);
    for _ in 0..90 {
        s.step(&Inputs::default());
    }
    let victory = lines(s.state());
    for want in [
        format!("{} WINS!", cpu.name()),
        quote(cpu).to_string(),
        "2 to 0".to_string(),
    ] {
        assert!(victory.contains(&want), "{want} in {victory:?}");
    }
    assert!(
        victory.iter().any(|l| l.contains("R: replay")),
        "{victory:?}"
    );
}

/// Pixels in a box that are strongly coloured: the brawlers are, the night stage's deck is not.
fn colourful(image: &RgbaImage, center: (i32, i32), half: (i32, i32)) -> u32 {
    let mut n = 0;
    for y in center.1 - half.1..center.1 + half.1 {
        for x in center.0 - half.0..center.0 + half.0 {
            if !(0..1280).contains(&x) || !(0..720).contains(&y) {
                continue;
            }
            let [r, g, b, _] = image.pixel(x as u32, y as u32);
            let (hi, lo) = (r.max(g).max(b), r.min(g).min(b));
            if hi - lo > 70 {
                n += 1;
            }
        }
    }
    n
}

#[test]
fn a_capture_of_a_hit_shows_both_fighters_and_the_health_bars() {
    let mut s = ember_against_the_cpu();
    // The CPU closes in and lands a few; capture two updates after a spark appears.
    until(&mut s, |s| {
        let f = &s.state().game.as_ref().unwrap().fight;
        let now = f.time.updates();
        f.hits >= 2 && f.puffs.iter().any(|p| !p.dust && now - p.born == 2)
    });
    let mut shots = Screenshots::for_game::<Knockabout>(None).expect("a GPU");
    let (image, described) = shots.described(&s, [1280, 720]).unwrap();
    image
        .write_png(&std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("knockabout_fight.png"))
        .unwrap();
    if let Some(described) = described {
        assert!(
            !described.contains("fallback") && !described.contains("warning"),
            "{described}"
        );
    }
    let fight = &s.state().game.as_ref().unwrap().fight;
    let to_f = |v: Fx| v.raw() as f32 / 65536.0;
    let screen = |x: Fx, y: Fx| {
        let sx = 640.0 + 3.0 * (to_f(x) - to_f(fight.cam_x));
        let sy = 360.0 - 3.0 * (to_f(y) + 28.0 + 15.0);
        (sx as i32, sy as i32)
    };
    for f in &fight.fighters {
        let n = colourful(&image, screen(f.pos.x, f.pos.y), (60, 80));
        assert!(n > 400, "{:?} shows {n} coloured pixels", f.brawler);
    }
    // An empty stretch of deck well away from both.
    let away = if fight.fighters[0].pos.x > Fx::ZERO {
        120
    } else {
        1160
    };
    assert!(
        colourful(&image, (away, 620), (60, 40)) < 100,
        "the deck is quiet"
    );
    // Both health bars: a warm fill at the left end of player one's (Ember is untouched) and the frames.
    let [r, g, b, _] = image.pixel(70, 46);
    assert!(
        r > 200 && g > 140 && b < 140,
        "player one's bar is full and gold: {:?}",
        [r, g, b]
    );
    assert!(
        colourful(&image, (1100, 46), (150, 20)) > 500,
        "the CPU's bar"
    );
    assert!(colourful(&image, (640, 60), (50, 50)) > 500, "the VS badge");
}

/// Where the screen text `text` is drawn.
fn text_at(out: &DrawList, text: &str) -> Option<WorldPos> {
    out.items().iter().find_map(|(_, _, item)| match item {
        DrawItem::StyledText { pos, text: t, .. } if t == text => Some(*pos),
        _ => None,
    })
}

#[test]
fn the_hud_is_laid_out_from_measured_sizes() {
    let mut s = Session::<Knockabout>::new(DEFAULT, 9, 60).unwrap();
    s.step(&Inputs::default());
    let mut out = DrawList::default();
    Knockabout::draw(s.state(), &mut out);
    let logo = out.items().iter().find_map(|(_, _, item)| match item {
        DrawItem::Sprite { center, sprite, .. } if *sprite == samples::sprites::LOGO => {
            Some(*center)
        }
        _ => None,
    });
    let at = |x: Fx, y: i32| WorldPos::from_units(x, Fx::from_int(y));
    assert_eq!(
        logo,
        Some(at(Fx::from_int(640), 70 + 96)),
        "the logo is centred"
    );
    let s = ember_against_the_cpu();
    let mut out = DrawList::default();
    Knockabout::draw(s.state(), &mut out);
    let cpu = s.state().game.as_ref().unwrap().brawlers[1];
    // Each side's P1 or CPU tag sits 20 pixels past its brawler's name, as wide as the font draws it.
    let width = |name: &str| {
        let w = FontId::DEFAULT.measure(24, name).unwrap()[0];
        Fx::from_int((w.raw() + 0xffff) >> 16)
    };
    let p1 = text_at(&out, "P1").unwrap();
    assert_eq!(p1, at(Fx::from_int(40 + 20) + width("EMBER"), 90));
    let tag = text_at(&out, "CPU").unwrap();
    assert_eq!(tag, at(Fx::from_int(1240 - 20) - width(cpu.name()), 90));
}
