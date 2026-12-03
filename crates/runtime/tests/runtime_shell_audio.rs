use audio::{AudioConfig, AudioPlayer, Bus, NullBackend};
use game::Settings;
use runtime::game_runner::apply_shell_settings;

#[test]
fn shell_volume_percentages_control_all_three_audio_buses() {
    let mut audio = AudioPlayer::new(NullBackend::silent(), AudioConfig::default());
    apply_shell_settings(
        &mut audio,
        Settings {
            master: 0,
            music: 50,
            effects: 100,
        },
    );
    assert_eq!(audio.volume(Bus::Master), 0.0);
    assert_eq!(audio.volume(Bus::Music), 0.5);
    assert_eq!(audio.volume(Bus::Sfx), 1.0);
}
