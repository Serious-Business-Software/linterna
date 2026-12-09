//! What the player does when the platform's audio session changes (F-146): iOS stops an app's audio for calls,
//! Siri and alarms, changes the output route when headphones come and go, and can reset its media services. The
//! policy turns those reports into restarting the output stream, setting the session up again, or silencing music.

use audio::{
    AudioBackend, AudioConfig, AudioPlayer, Bus, Mixer, NullBackend, PlayParams, RouteChange,
    SessionAction, SessionEvent, SessionPolicy, StreamedSound, decode_ogg,
};
use std::num::{NonZeroU8, NonZeroU32};
use std::sync::Arc;

fn player() -> AudioPlayer<NullBackend> {
    AudioPlayer::new(
        NullBackend::recording(),
        AudioConfig::from_json("{}").unwrap(),
    )
}

#[test]
fn an_interruption_restarts_the_stream_when_it_ends() {
    let mut policy = SessionPolicy::default();
    assert_eq!(policy.handle(SessionEvent::InterruptionBegan), None);
    assert_eq!(
        policy.handle(SessionEvent::InterruptionEnded),
        Some(SessionAction::Restart)
    );
}

#[test]
fn an_interruption_with_no_end_restarts_on_return_to_the_foreground() {
    let mut policy = SessionPolicy::default();
    policy.handle(SessionEvent::InterruptionBegan);
    assert_eq!(policy.handle(SessionEvent::Background), None);
    assert_eq!(
        policy.handle(SessionEvent::Foreground),
        Some(SessionAction::Restart)
    );
    assert_eq!(policy.handle(SessionEvent::Foreground), None, "only once");
}

#[test]
fn a_plain_trip_to_the_background_does_nothing() {
    let mut policy = SessionPolicy::default();
    assert_eq!(policy.handle(SessionEvent::Background), None);
    assert_eq!(policy.handle(SessionEvent::Foreground), None);
}

#[test]
fn route_changes_that_move_the_output_restart_the_stream() {
    let mut policy = SessionPolicy::default();
    for change in [
        RouteChange::NewDevice,
        RouteChange::OldDeviceUnavailable,
        RouteChange::ConfigurationChange,
    ] {
        assert_eq!(
            policy.handle(SessionEvent::RouteChanged(change)),
            Some(SessionAction::Restart),
            "{change:?}"
        );
    }
    for change in [RouteChange::CategoryChange, RouteChange::Other] {
        assert_eq!(
            policy.handle(SessionEvent::RouteChanged(change)),
            None,
            "{change:?}"
        );
    }
}

#[test]
fn a_media_services_reset_sets_the_session_up_again() {
    let mut policy = SessionPolicy::default();
    assert_eq!(
        policy.handle(SessionEvent::MediaServicesReset),
        Some(SessionAction::Reconfigure)
    );
}

#[test]
fn work_in_the_background_waits_for_the_foreground_and_the_strongest_wins() {
    let mut policy = SessionPolicy::default();
    policy.handle(SessionEvent::Background);
    assert_eq!(
        policy.handle(SessionEvent::RouteChanged(RouteChange::NewDevice)),
        None
    );
    assert_eq!(policy.handle(SessionEvent::MediaServicesReset), None);
    assert_eq!(policy.handle(SessionEvent::InterruptionEnded), None);
    assert_eq!(
        policy.handle(SessionEvent::Foreground),
        Some(SessionAction::Reconfigure)
    );
}

#[test]
fn other_apps_audio_silences_the_music_at_once() {
    let mut policy = SessionPolicy::default();
    policy.handle(SessionEvent::Background);
    assert_eq!(
        policy.handle(SessionEvent::OtherAudio(true)),
        Some(SessionAction::SilenceMusic(true))
    );
    assert_eq!(
        policy.handle(SessionEvent::OtherAudio(false)),
        Some(SessionAction::SilenceMusic(false))
    );
}

#[test]
fn silenced_music_keeps_the_wanted_volume() {
    let mut p = player();
    p.set_volume(Bus::Music, 0.6);
    p.silence_music(true);
    assert_eq!(p.backend().volume(Bus::Music), 0.0);
    assert_eq!(p.volume(Bus::Music), 0.6, "the setting is unchanged");
    p.set_volume(Bus::Music, 0.4);
    assert_eq!(
        p.backend().volume(Bus::Music),
        0.0,
        "a settings change while silenced waits"
    );
    p.set_volume(Bus::Sfx, 0.5);
    assert_eq!(p.backend().volume(Bus::Sfx), 0.5, "effects still play");
    p.silence_music(false);
    assert_eq!(p.backend().volume(Bus::Music), 0.4);
    assert_eq!(p.volume(Bus::Music), 0.4);
}

#[test]
fn the_player_restarts_its_backend() {
    let mut p = player();
    assert_eq!(p.backend().restarts(), 0);
    p.restart().unwrap();
    p.restart().unwrap();
    assert_eq!(p.backend().restarts(), 2);
}

fn ogg(rate: u32, frames: usize) -> Vec<u8> {
    let planar = vec![
        (0..frames)
            .map(|i| 0.4 * (i as f32 * 0.031).sin())
            .collect::<Vec<f32>>(),
    ];
    let mut enc = vorbis_enc::EncoderBuilder::new(
        NonZeroU32::new(rate).unwrap(),
        NonZeroU8::new(1).unwrap(),
        Vec::new(),
    )
    .stream_serial(7)
    .build()
    .unwrap();
    enc.encode_audio_block(&planar).unwrap();
    enc.finish().unwrap()
}

fn render(m: &mut Mixer, frames: usize) -> Vec<f32> {
    let mut out = vec![0.0; frames * 2];
    for chunk in out.chunks_mut(512) {
        m.render_stereo(chunk);
    }
    out
}

/// A restart keeps the mixer, so a streamed sound goes on from where it was, at the new device's rate, exactly as
/// the same sound decoded whole does.
#[test]
fn a_stream_carries_on_across_a_restart_at_a_new_rate() {
    let bytes = ogg(22_050, 20_000);
    let pcm = Arc::new(decode_ogg(&bytes).unwrap());
    let sound = Arc::new(StreamedSound::from_ogg(bytes).unwrap());
    let params = PlayParams {
        bus: Bus::Sfx,
        volume: 0.8,
        pan: 0.2,
        looping: false,
    };
    let (mut decoded, mut streamed) = (Mixer::new(48_000), Mixer::new(48_000));
    decoded.play_one_shot(pcm, params);
    streamed.play_stream(sound.decoder(false).unwrap(), params);
    render(&mut decoded, 9_000);
    render(&mut streamed, 9_000);
    decoded.set_sample_rate(44_100);
    streamed.set_sample_rate(44_100);
    assert_eq!(streamed.active_streams(), 1, "the stream is still playing");
    let (a, b) = (render(&mut streamed, 34_000), render(&mut decoded, 34_000));
    assert!(
        a.iter().any(|x| x.abs() > 0.01),
        "the stream is heard after the restart"
    );
    for (i, (x, y)) in a.iter().zip(&b).enumerate() {
        assert!((x - y).abs() < 1e-4, "sample {i}: {x} vs {y}");
    }
    assert_eq!(streamed.active_streams(), 0, "and ends with the sound");
}

/// Streamed music survives a restart and is silenced and given back like decoded music.
#[test]
fn streamed_music_survives_a_restart_and_silencing() {
    let cfg = r#"{"sounds":{"theme":"t.ogg"},"music":{"sound":"theme","volume":0.5},"stream":{"sounds":["theme"]}}"#;
    let mut p = AudioPlayer::new(
        NullBackend::recording(),
        AudioConfig::from_json(cfg).unwrap(),
    );
    p.load_sound_bytes("theme", &ogg(22_050, 4_000)).unwrap();
    assert!(p.is_streamed("theme"));
    p.start_configured_music();
    p.set_volume(Bus::Music, 0.7);
    p.silence_music(true);
    p.restart().unwrap();
    assert_eq!(p.backend().music_playing(), Some("theme"));
    assert_eq!(p.backend().volume(Bus::Music), 0.0);
    p.silence_music(false);
    assert_eq!(p.backend().volume(Bus::Music), 0.7);
    assert_eq!(p.backend().restarts(), 1);
}
