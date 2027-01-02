//! DrawList -> TiaFrame projection (sprites, missiles, ball, asymmetric playfield walls and 3x5 HUD digits)
//! and 2-channel TIA polynomial audio synthesis from game events.

use atari2600::project::{Projector, Scene};
use atari2600::sound::{TiaPatch, TiaSynth};
use atari2600::tia::{TiaFrame, render_rgba};
use fixed::{Fx, Vec2Fx, WorldPos};
use game::text::{Align, FontId};
use game::{Color, DrawIds, DrawItem, DrawList, Event, FillShape, Screen, Space, View};

fn screen_160x192() -> Screen {
    Screen {
        size: [160, 192],
        ..Screen::PORTRAIT
    }
}

#[test]
fn projector_assigns_players_missiles_ball_and_asymmetric_playfield_digits() {
    let mut list = DrawList::default();
    let mut ids = DrawIds::new(1);

    // Arena top and bottom walls -> wide rects (> 32 px), projected onto the 40x48 playfield.
    list.push_in(
        Space::Screen,
        ids.one(),
        true,
        DrawItem::Rect {
            center: WorldPos::from_units(Fx::from_int(80), Fx::from_int(2)),
            half: Vec2Fx::new(Fx::from_int(80), Fx::from_int(2)),
            color: Color::Blue,
        },
    );

    // Primary hero ship -> Player 0 (8x8 at X=40..48, Y=150..158).
    list.push_in(
        Space::Screen,
        ids.one(),
        true,
        DrawItem::Rect {
            center: WorldPos::from_units(Fx::from_int(44), Fx::from_int(154)),
            half: Vec2Fx::new(Fx::from_int(4), Fx::from_int(4)),
            color: Color::Cyan,
        },
    );

    // Hero shot -> narrow rect matching Player 0 color -> Missile 0.
    list.push_in(
        Space::Screen,
        ids.one(),
        true,
        DrawItem::Rect {
            center: WorldPos::from_units(Fx::from_int(44), Fx::from_int(120)),
            half: Vec2Fx::new(Fx::from_int(1), Fx::from_int(4)),
            color: Color::Cyan,
        },
    );

    // Enemy drone -> Player 1 (circle radius 4 at X=110, Y=50).
    list.push_in(
        Space::Screen,
        ids.one(),
        true,
        DrawItem::Circle {
            center: WorldPos::from_units(Fx::from_int(110), Fx::from_int(50)),
            radius: Fx::from_int(4),
            color: Color::Red,
        },
    );

    // Enemy shot -> narrow rect matching Player 1 color -> Missile 1.
    list.push_in(
        Space::Screen,
        ids.one(),
        true,
        DrawItem::Rect {
            center: WorldPos::from_units(Fx::from_int(110), Fx::from_int(74)),
            half: Vec2Fx::new(Fx::from_int(1), Fx::from_int(4)),
            color: Color::Red,
        },
    );

    // Collectible core -> narrow item in playfield color -> Ball.
    list.push_in(
        Space::Screen,
        ids.one(),
        true,
        DrawItem::Fill {
            center: WorldPos::from_units(Fx::from_int(80), Fx::from_int(96)),
            half: Vec2Fx::new(Fx::from_int(2), Fx::from_int(4)),
            shape: FillShape::Rect,
            color: Color::Blue.rgba(),
            layer: 1,
        },
    );

    // Score number in HUD -> 3x5 playfield digits.
    list.push_in(
        Space::Screen,
        ids.one(),
        true,
        DrawItem::Number {
            pos: WorldPos::from_units(Fx::from_int(80), Fx::from_int(18)),
            value: 42,
            digit_height: Fx::from_int(20),
            color: Color::Yellow,
        },
    );

    let mut projector = Projector::new();
    let mut frame = TiaFrame::new();
    projector.project(
        &Scene {
            list: &list,
            view: View {
                center: WorldPos::default(),
                half_height: Fx::from_int(96),
            },
            screen: screen_160x192(),
            background: Some(Color::Black),
        },
        &mut frame,
    );

    assert_eq!(frame.colubk, 0x00);
    assert_ne!(frame.colup0, 0x00);
    assert_ne!(frame.colup1, 0x00);
    assert_ne!(frame.colupf, 0x00);

    // Player 0 positioned near X=40 and active on scanline 154.
    assert_eq!(frame.player0.x, 40);
    assert_ne!(frame.player0.lines[154], 0);

    // Missile 0 active on scanline 120.
    assert!(frame.missile0.enabled_at(120));

    // Player 1 positioned near X=106 and active on scanline 50.
    assert_eq!(frame.player1.x, 106);
    assert_ne!(frame.player1.lines[50], 0);

    // Missile 1 active on scanline 74.
    assert!(frame.missile1.enabled_at(74));

    // Ball active on scanline 96.
    assert!(frame.ball.enabled_at(96));

    // Top wall fills row 0 playfield across left and right halves.
    assert!(frame.pf(0, 0));
    assert!(frame.pf(39, 0));

    // Score "42" stamped playfield cells in rows 2..7.
    let digit_cells: usize = (2..8)
        .flat_map(|r| (0..40).map(move |c| (c, r)))
        .filter(|&(c, r)| frame.pf(c, r))
        .count();
    assert!(
        digit_cells >= 12,
        "expected score digits in playfield, got {digit_cells}"
    );

    // Rendered RGBA image is non-black at hero, enemy, ball, and wall positions.
    let rgba = render_rgba(&frame);
    let non_black = |x: usize, y: usize| {
        let i = (y * 160 + x) * 4;
        rgba[i] != 0 || rgba[i + 1] != 0 || rgba[i + 2] != 0
    };
    assert!(non_black(44, 154), "hero P0 visible");
    assert!(non_black(110, 50), "enemy P1 visible");
    assert!(non_black(80, 96), "ball visible");
    assert!(non_black(10, 1), "top wall visible");
}

#[test]
fn projector_maps_world_space_and_text_banners_to_playfield() {
    let mut list = DrawList::default();
    list.push(
        1,
        true,
        DrawItem::Rect {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half: Vec2Fx::new(Fx::from_int(1), Fx::from_int(1)),
            color: Color::Orange,
        },
    );
    list.push_in(
        Space::Screen,
        2,
        true,
        DrawItem::Text {
            pos: WorldPos::from_units(Fx::from_int(80), Fx::from_int(24)),
            text: "GO".into(),
            font: FontId::DEFAULT,
            px: 16,
            color: Color::White,
            align: Align::Center,
            max_width: None,
            layer: 2,
        },
    );

    let mut projector = Projector::new();
    let mut frame = TiaFrame::new();
    projector.project(
        &Scene {
            list: &list,
            view: View {
                center: WorldPos::default(),
                half_height: Fx::from_int(12),
            },
            screen: screen_160x192(),
            background: None,
        },
        &mut frame,
    );

    // World center (0, 0) maps to screen center (80, 96) on Player 0.
    assert!(
        (72..=80).contains(&frame.player0.x),
        "x={}",
        frame.player0.x
    );
    assert_ne!(frame.player0.lines[96], 0);
    // "GO" text stamps playfield bits around Y=24 (PF rows 6..11).
    let text_lit = (5..12).any(|r| (0..40).any(|c| frame.pf(c, r)));
    assert!(text_lit);
}

#[test]
fn tia_synth_triggers_two_channels_and_decays_cleanly_over_frames() {
    let mut synth = TiaSynth::new().with_patch(
        "custom_ping",
        TiaPatch {
            audc: 12,
            audf_start: 9,
            audf_step: -1,
            audv_start: 14,
            frames: 3,
            priority: 10,
        },
    );

    let idle = synth.step(&[]);
    assert_eq!(idle[0].audv, 0);
    assert_eq!(idle[1].audv, 0);

    // Emit two simultaneous sound events -> both TIA channels become active.
    let events = [
        Event {
            kind: "custom_ping",
            id: 0,
            value: 0,
        },
        Event {
            kind: "boom",
            id: 1,
            value: 0,
        },
    ];
    let f0 = synth.step(&events);
    assert_eq!(f0[0].audc, 12);
    assert_eq!(f0[0].audf, 9);
    assert_eq!(f0[0].audv, 14);
    assert_eq!(
        f0[1].audc, 8,
        "boom uses TIA 9-bit white noise distortion 8"
    );
    assert!(f0[1].audv > 0);

    // Next frames pitch-slide and decay channel 0 to silence after 3 frames.
    let f1 = synth.step(&[]);
    assert_eq!(f1[0].audf, 8);
    assert!(f1[0].audv < f0[0].audv && f1[0].audv > 0);
    let f2 = synth.step(&[]);
    assert_eq!(f2[0].audf, 7);
    assert!(f2[0].audv > 0);
    let f3 = synth.step(&[]);
    assert_eq!(f3[0].audv, 0, "custom_ping finished after 3 frames");

    // System events (save/ask) are ignored and make no noise.
    let mut quiet = TiaSynth::new();
    let sys = quiet.step(&[Event {
        kind: "save.write",
        id: 0,
        value: 0,
    }]);
    assert_eq!(sys[0].audv, 0);
    assert_eq!(sys[1].audv, 0);
}
