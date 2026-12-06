//! A game's emitted events play the sounds its audio config names (F-78).

use linterna::audio::{Bus, NullBackend};
use linterna::prelude::*;
use std::io::Cursor;

fn tiny_wav() -> Vec<u8> {
    let mut buf = Vec::new();
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 22_050,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut w = hound::WavWriter::new(Cursor::new(&mut buf), spec).unwrap();
    for s in [0i16, 16_000, -16_000, 0] {
        w.write_sample(s).unwrap();
    }
    w.finalize().unwrap();
    buf
}

const CONFIG: &str =
    r#"{"sounds":{"beep":"beep.wav"},"events":{"bump":{"sound":"beep","bus":"sfx","volume":0.5}}}"#;

#[test]
fn an_emitted_event_plays_its_configured_sound() {
    let sounds = Sounds::new(CONFIG).file("beep", &tiny_wav());
    let mut player = sounds.player(NullBackend::recording()).unwrap();
    let mut ctx = TickCtx::new(1, 0);
    ctx.emit("bump", 0, 0);
    ctx.emit("unmapped", 0, 0);
    player.handle_events(ctx.events(), 0.0, 10.0);
    let played = player.backend().recorded();
    assert_eq!(played.len(), 1);
    assert_eq!(played[0].sound, "beep");
    assert_eq!(played[0].bus, Bus::Sfx);
}

#[test]
fn a_config_naming_a_missing_sound_or_a_bad_file_is_refused() {
    let missing = r#"{"sounds":{},"events":{"bump":{"sound":"beep"}}}"#;
    assert!(Sounds::new(missing).player(NullBackend::silent()).is_err());
    let corrupt = Sounds::new(CONFIG).file("beep", b"not audio");
    assert!(corrupt.player(NullBackend::silent()).is_err());
}

#[test]
fn play_is_reachable_from_the_prelude() {
    let _ = play::<Never>;
}

struct Never;

impl Game for Never {
    type Config = ();
    type State = ();
    const NAME: &'static str = "never";
    const TICK_RATE: u32 = 60;
    fn init(_: &(), _: u32) -> Result<(), ConfigError> {
        Ok(())
    }
    fn tick(_: &mut (), _: &Inputs, _: &mut TickCtx) {}
    fn hash(_: &(), _: &mut StateHasher) {}
    fn draw(_: &(), _: &mut DrawList) {}
    fn view(_: &()) -> View {
        View {
            center: WorldPos::from_units(Fx::ZERO, Fx::ZERO),
            half_height: Fx::ONE,
        }
    }
}
