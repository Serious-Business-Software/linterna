//! Pong's sounds: its audio config and WAV assets, embedded in the binary.

/// Builds Pong's audio player from its embedded config and WAV assets.
#[cfg(feature = "audio")]
pub fn audio_player<B: audio::AudioBackend>(backend: B) -> anyhow::Result<audio::AudioPlayer<B>> {
    let cfg = audio::AudioConfig::from_json(include_str!("../audio.json"))?;
    let mut player = audio::AudioPlayer::new(backend, cfg);
    player.load_sound_bytes("paddle_hit", include_bytes!("../assets/paddle_hit.wav"))?;
    player.load_sound_bytes("score", include_bytes!("../assets/score.wav"))?;
    player.load_sound_bytes("win", include_bytes!("../assets/win.wav"))?;
    player.start_configured_music();
    Ok(player)
}
