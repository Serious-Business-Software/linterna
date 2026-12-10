//! The UI host's input in both runners comes from the same host events `LiveInput` reads: the mouse in Q16 virtual
//! pixels through the letterbox, whole wheel notches, touch contacts and text, each given to one due tick; Backspace,
//! Enter and Escape reach a field only while it is edited; losing focus clears it all once. Presentation cues play
//! through the game's audio config.

use audio::{AudioConfig, AudioPlayer, Bus, NullBackend};
use fixed::{Fx, Vec2Fx};
use game::mouse_buttons::{LEFT, RIGHT};
use runtime::input::{DeviceEvent as D, HostEvent, KeyCode, MouseButton, TextEvent, TouchPhase};
use runtime::ui_feed::{AudioCues, UiFeed};
use ui::{CueSink, UiCue, UiPointer, UiTouch};

fn dev(event: D) -> HostEvent {
    HostEvent::Device(event)
}

fn at(x: f64, y: f64) -> Vec2Fx {
    Vec2Fx::new(Fx((x * 65536.0) as i32), Fx((y * 65536.0) as i32))
}

#[test]
fn the_pointer_is_in_virtual_pixels_through_the_letterbox() {
    let mut feed = UiFeed::new([1280, 720]);
    feed.ingest(&[dev(D::Pointer([640.5, 360.25]))], false);
    assert_eq!(feed.take_tick().pointer.pos, Some(at(640.5, 360.25)));
    feed.ingest(
        &[
            HostEvent::Viewport([2560, 1440]),
            dev(D::Pointer([1281.0, 721.0])),
        ],
        false,
    );
    assert_eq!(feed.take_tick().pointer.pos, Some(at(640.5, 360.5)));
    // A 1600 by 720 window has 160 pixel bars on each side: a point in the left bar is off the virtual screen.
    feed.ingest(
        &[
            HostEvent::Viewport([1600, 720]),
            dev(D::Pointer([100.0, 100.0])),
        ],
        false,
    );
    let pos = feed.take_tick().pointer.pos.unwrap();
    assert!(pos.x < Fx::ZERO, "{pos:?}");
    feed.ingest(&[dev(D::Pointer([800.0, 360.0]))], false);
    assert_eq!(feed.take_tick().pointer.pos, Some(at(640.0, 360.0)));
    feed.ingest(&[dev(D::PointerLeft)], false);
    assert_eq!(feed.take_tick().pointer, UiPointer::default());
}

#[test]
fn buttons_are_held_and_the_wheel_gives_whole_notches_once() {
    let mut feed = UiFeed::new([1280, 720]);
    let press = |b, down| dev(D::MouseButton(b, down));
    feed.ingest(
        &[
            press(MouseButton::Left, true),
            press(MouseButton::Right, true),
        ],
        false,
    );
    assert_eq!(feed.take_tick().pointer.buttons, LEFT | RIGHT);
    assert_eq!(feed.take_tick().pointer.buttons, LEFT | RIGHT, "held");
    feed.ingest(&[press(MouseButton::Left, false)], false);
    assert_eq!(feed.take_tick().pointer.buttons, RIGHT);
    feed.ingest(&[dev(D::WheelLines(0.5)), dev(D::WheelLines(0.75))], false);
    assert_eq!(feed.take_tick().pointer.wheel, 1);
    assert_eq!(feed.take_tick().pointer.wheel, 0);
    feed.ingest(
        &[dev(D::WheelLines(0.75)), dev(D::WheelPixels(-48.0))],
        false,
    );
    assert_eq!(feed.take_tick().pointer.wheel, -2);
}

#[test]
fn touches_and_text_go_to_one_tick_in_order() {
    let mut feed = UiFeed::new([640, 360]);
    let touch = |phase, px| dev(D::Touch { id: 4, phase, px });
    feed.ingest(
        &[
            touch(TouchPhase::Start, [10.0, 20.0]),
            HostEvent::Text(TextEvent::Preedit("ka".into())),
            touch(TouchPhase::End, [10.5, 20.0]),
            HostEvent::Text(TextEvent::Commit("か".into())),
        ],
        false,
    );
    let tick = feed.take_tick();
    assert_eq!(
        tick.touches,
        vec![
            UiTouch {
                id: 4,
                phase: ui::TouchPhase::Start,
                pos: at(20.0, 40.0)
            },
            UiTouch {
                id: 4,
                phase: ui::TouchPhase::End,
                pos: at(21.0, 40.0)
            },
        ]
    );
    assert_eq!(
        tick.text,
        vec![
            ui::TextEvent::Preedit("ka".into()),
            ui::TextEvent::Commit("か".into())
        ]
    );
    assert_eq!(feed.take_tick(), Default::default());
}

#[test]
fn editing_keys_reach_only_an_edited_field() {
    let mut feed = UiFeed::new([1280, 720]);
    let keys = [
        dev(D::Key(KeyCode::Backspace, true)),
        dev(D::Key(KeyCode::Enter, true)),
        dev(D::Key(KeyCode::Escape, true)),
        dev(D::Key(KeyCode::Escape, false)),
        dev(D::Key(KeyCode::KeyA, true)),
    ];
    feed.ingest(&keys, false);
    assert!(feed.take_tick().text.is_empty());
    feed.ingest(&keys, true);
    assert_eq!(
        feed.take_tick().text,
        vec![
            ui::TextEvent::Erase,
            ui::TextEvent::Submit,
            ui::TextEvent::Cancel
        ]
    );
}

#[test]
fn losing_focus_clears_everything_and_blurs_once() {
    let mut feed = UiFeed::new([1280, 720]);
    feed.ingest(
        &[
            dev(D::Pointer([5.0, 5.0])),
            dev(D::MouseButton(MouseButton::Left, true)),
            HostEvent::Text(TextEvent::Commit("x".into())),
            dev(D::Focus(false)),
        ],
        false,
    );
    assert!(feed.take_blur());
    assert!(!feed.take_blur());
    assert_eq!(feed.take_tick(), Default::default());
}

#[test]
fn cues_play_the_sound_the_audio_config_maps() {
    let wav = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../pong/assets/score.wav"
    ))
    .unwrap();
    let config = r#"{"sounds":{"tick":"tick.wav"},"events":{"ui.hover":{"sound":"tick","bus":"sfx","volume":0.25}}}"#;
    let mut player = AudioPlayer::new(
        NullBackend::recording(),
        AudioConfig::from_json(config).unwrap(),
    );
    player.load_sound_bytes("tick", &wav).unwrap();
    let theme = ui::Theme::default();
    let cues = [
        UiCue::Hover(game::WidgetId(1)),
        UiCue::Scroll(game::WidgetId(2)),
    ];
    ui::play_cues(&theme, &cues, &mut AudioCues(&mut player));
    let played = player.backend().recorded();
    assert_eq!(played.len(), 1, "only the mapped cue plays: {played:?}");
    assert_eq!(
        (played[0].sound.as_str(), played[0].bus),
        ("tick", Bus::Sfx)
    );
    assert_eq!(played[0].volume, 0.25);
    AudioCues(&mut player).play("not.mapped");
    assert_eq!(player.backend().recorded().len(), 1);
}
