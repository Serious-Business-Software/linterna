use app::game_cmd::build_play_audio_with_settings;
use audio::{AudioBackend, Bus, NullBackend, PlayParams, SoundData};
use game::Settings;
use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct MusicProbe {
    backend: NullBackend,
    start_volume: Rc<Cell<Option<f32>>>,
}

impl AudioBackend for MusicProbe {
    fn play_one_shot(&mut self, name: &str, sound: &Arc<SoundData>, params: PlayParams) {
        self.backend.play_one_shot(name, sound, params);
    }

    fn play_music(&mut self, name: &str, sound: &Arc<SoundData>, volume: f32) {
        self.start_volume.set(Some(self.volume(Bus::Master)));
        self.backend.play_music(name, sound, volume);
    }

    fn stop_music(&mut self) {
        self.backend.stop_music();
    }

    fn set_volume(&mut self, bus: Bus, volume: f32) {
        self.backend.set_volume(bus, volume);
    }

    fn volume(&self, bus: Bus) -> f32 {
        self.backend.volume(bus)
    }
}

#[test]
fn restored_volumes_apply_before_the_music_starts() {
    let dir =
        Scratch(std::env::temp_dir().join(format!("linterna-shell-audio-{}", std::process::id())));
    std::fs::create_dir(&dir.0).unwrap();
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../pong/assets/paddle_hit.wav");
    std::fs::copy(fixture, dir.0.join("music.wav")).unwrap();
    let config = dir.0.join("audio.json");
    std::fs::write(
        &config,
        r#"{"sounds":{"theme":"music.wav"},"music":{"sound":"theme"}}"#,
    )
    .unwrap();

    let start_volume = Rc::new(Cell::new(None));
    let options = Settings {
        master: 0,
        music: 70,
        effects: 100,
    };
    let audio = build_play_audio_with_settings(Some(&config), None, false, Some(options), || {
        Box::new(MusicProbe {
            backend: NullBackend::silent(),
            start_volume: start_volume.clone(),
        })
    })
    .unwrap()
    .unwrap();

    assert_eq!(start_volume.get(), Some(0.0));
    assert_eq!(audio.volume(Bus::Music), 0.7);
}
