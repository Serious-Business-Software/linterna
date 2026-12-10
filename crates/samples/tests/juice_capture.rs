//! Juice lab on screen: the labels name every switch and its key, the bindings parse with keys 1 to 7 on player
//! two, and a headless capture draws the hit flash, bloom and the CRT with no fallback.

use linterna::bindings::{Action, ActionMap, InputSource};
use linterna::prelude::*;
use linterna::screenshot::{RgbaImage, Screenshots};
use samples::juice::hud::{KEYS, lines};
use samples::juice::{BINDINGS, Effects, JuiceLab};

fn hit(effects: Effects) -> Session<JuiceLab> {
    let mut session = Session::<JuiceLab>::new(effects, 5, 60).unwrap();
    while session.state().arena.hits == 0 {
        let pad = session.state().arena.autopilot();
        let mut inputs = Inputs::default();
        inputs.players[0].axis = pad.axis;
        if pad.punch {
            inputs.players[0].buttons = buttons::ACTION;
        }
        session.step(&inputs);
    }
    session
}

#[test]
fn the_labels_name_every_switch_and_its_key() {
    let session = Session::<JuiceLab>::new(Effects::default(), 5, 60).unwrap();
    let lines = lines(session.state());
    assert_eq!(lines[0], "Juice lab");
    assert!(lines.contains(&"1  Hit stop  off".to_string()), "{lines:?}");
    assert!(lines.contains(&"7  Bloom  off".to_string()), "{lines:?}");
    assert!(
        lines.contains(&"Round 1    Knockouts 0 of 3".to_string()),
        "{lines:?}"
    );
    assert_eq!(lines.last().unwrap(), KEYS);

    let mut session = session;
    let mut press = Inputs::default();
    press.players[1].buttons = buttons::ACTION;
    session.step(&press);
    let lines = samples::juice::hud::lines(session.state());
    assert!(lines.contains(&"1  Hit stop  on".to_string()), "{lines:?}");
    assert!(
        lines.contains(&"next round".to_string()),
        "hit stop waits for the next round"
    );
}

#[test]
fn the_bindings_put_the_switches_on_the_number_keys() {
    let map = ActionMap::from_json(BINDINGS).expect("the bindings parse");
    let key = |token: &str| vec![InputSource::parse(token).unwrap()];
    assert_eq!(map.sources(1, Action::Action), key("key:Digit1"));
    assert_eq!(map.sources(1, Action::Sleep), key("key:Digit7"));
    assert_eq!(map.sources(2, Action::Action), key("key:Digit0"));
    assert!(
        map.sources(0, Action::Interact)
            .contains(&InputSource::parse("key:KeyR").unwrap())
    );
    assert!(
        map.sources(0, Action::Action)
            .contains(&InputSource::parse("key:Space").unwrap())
    );
}

/// The brightness of a 10 by 10 box around the world point `at` in a 640 by 360 capture of the still ring.
fn brightness(image: &RgbaImage, at: Vec2Fx) -> u64 {
    let scale = 360.0 / 14.0;
    let to_f = |v: Fx| v.raw() as f32 / 65536.0;
    let (cx, cy) = (320.0 + to_f(at.x) * scale, 180.0 - to_f(at.y) * scale);
    let mut total = 0;
    for y in cy as u32 - 5..cy as u32 + 5 {
        for x in cx as u32 - 5..cx as u32 + 5 {
            let p = image.pixel(x, y);
            total += u64::from(p[0]) + u64::from(p[1]) + u64::from(p[2]);
        }
    }
    total
}

#[test]
fn a_capture_draws_the_flash_bloom_and_crt_with_no_fallback() {
    let mut shots = Screenshots::for_game::<JuiceLab>(None).expect("a GPU");
    let juiced = hit(Effects::ALL);
    let (image, described) = shots.described(&juiced, [640, 360]).unwrap();
    let described = described.expect("the plan is not the default");
    assert!(
        described.contains("bloom") && described.contains("crt"),
        "{described}"
    );
    assert!(
        !described.contains("fallback") && !described.contains("warning"),
        "{described}"
    );
    image
        .write_png(&std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("juice_all.png"))
        .unwrap();

    // Flash alone against nothing: the same state, the hit bot whiter.
    let flash = Effects {
        flash: true,
        ..Effects::default()
    };
    let (lit, plain) = (hit(flash), hit(Effects::default()));
    assert_eq!(
        lit.state().arena.round_hash(),
        plain.state().arena.round_hash()
    );
    let bot = lit
        .state()
        .arena
        .bots
        .iter()
        .find(|b| b.flash > 0)
        .expect("a flashing bot")
        .pos;
    let (lit_image, none) = shots.described(&lit, [640, 360]).unwrap();
    assert!(none.is_none(), "flash alone needs no post passes");
    let plain_image = shots.image(&plain, [640, 360]).unwrap();
    let (a, b) = (brightness(&lit_image, bot), brightness(&plain_image, bot));
    assert!(a > b + 3000, "{a} against {b}");
    plain_image
        .write_png(&std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("juice_plain.png"))
        .unwrap();
}
