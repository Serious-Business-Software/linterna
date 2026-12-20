//! The backends forward directed voices: `NullBackend` records them, the desktop backend hands them to its
//! mixer, and a backend that implements neither new method still compiles.

use audio::{
    AudioBackend, AudioCommand, AudioConfig, AudioPlayer, Bus, DirectedCmd, NullBackend, PcmSource,
    PlayParams,
};

fn params() -> PlayParams {
    PlayParams {
        bus: Bus::Music,
        volume: 0.5,
        pan: 0.0,
        looping: true,
    }
}

#[test]
fn null_backend_records_the_start_and_the_six_controls() {
    let mut player = AudioPlayer::new(NullBackend::recording(), AudioConfig::default());
    let source = PcmSource::new_at(48_000, 96_000, 2_400);
    player.play_directed(7, source, params());
    player.pause_directed(7);
    player.resume_directed(7);
    player.seek_directed(7, 4_800);
    player.set_directed_looping(7, false);
    player.set_directed_volume(7, 0.25);
    player.stop_directed(7);
    let commands = player.backend().commands();
    assert_eq!(commands.len(), 7, "{commands:?}");
    assert_eq!(
        commands[0],
        AudioCommand::Directed {
            id: 7,
            cmd: DirectedCmd::Start {
                bus: Bus::Music,
                volume: 0.5,
                looping: true
            },
        }
    );
    assert_eq!(
        commands[1],
        AudioCommand::Directed {
            id: 7,
            cmd: DirectedCmd::Pause
        }
    );
    assert_eq!(
        commands[2],
        AudioCommand::Directed {
            id: 7,
            cmd: DirectedCmd::Resume
        }
    );
    assert_eq!(
        commands[3],
        AudioCommand::Directed {
            id: 7,
            cmd: DirectedCmd::Seek(4_800)
        }
    );
    assert_eq!(
        commands[4],
        AudioCommand::Directed {
            id: 7,
            cmd: DirectedCmd::Loop(false)
        }
    );
    assert_eq!(
        commands[5],
        AudioCommand::Directed {
            id: 7,
            cmd: DirectedCmd::Volume(0.25)
        }
    );
    assert_eq!(
        commands[6],
        AudioCommand::Directed {
            id: 7,
            cmd: DirectedCmd::Stop
        }
    );
}

#[test]
fn a_silent_null_backend_records_nothing() {
    let mut backend = NullBackend::silent();
    backend.play_directed(1, PcmSource::new(48_000, 10), params());
    backend.control_directed(1, DirectedCmd::Stop);
    assert!(backend.commands().is_empty());
}

#[test]
fn a_start_control_is_ignored_by_null_backend() {
    let mut backend = NullBackend::recording();
    backend.control_directed(
        5,
        DirectedCmd::Start {
            bus: Bus::Sfx,
            volume: 1.0,
            looping: false,
        },
    );
    assert!(
        backend.commands().is_empty(),
        "Start is recorded by play_directed only"
    );
    backend.control_directed(5, DirectedCmd::Pause);
    assert_eq!(backend.commands().len(), 1);
    assert_eq!(
        backend.commands()[0],
        AudioCommand::Directed {
            id: 5,
            cmd: DirectedCmd::Pause
        }
    );
}

#[test]
fn the_desktop_backend_forwards_directed_calls() {
    let source = PcmSource::new(48_000, 4_800);
    if let Ok(mut backend) = audio::DesktopBackend::try_new() {
        backend.play_directed(1, source, params());
        backend.control_directed(1, DirectedCmd::Pause);
        backend.control_directed(1, DirectedCmd::Resume);
        backend.control_directed(1, DirectedCmd::Seek(100));
        backend.control_directed(1, DirectedCmd::Loop(false));
        backend.control_directed(1, DirectedCmd::Volume(0.5));
        backend.control_directed(1, DirectedCmd::Stop);
        backend.set_volume(Bus::Music, 0.5);
        assert_eq!(backend.volume(Bus::Music), 0.5);
    }
}

/// A recording backend behind a trait object, sharing its log with the test.
#[derive(Clone, Default)]
struct Shared {
    log: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
}

impl AudioBackend for Shared {
    fn play_one_shot(
        &mut self,
        _name: &str,
        _sound: &std::sync::Arc<audio::SoundData>,
        _: PlayParams,
    ) {
    }
    fn play_music(&mut self, _name: &str, _sound: &std::sync::Arc<audio::SoundData>, _: f32) {}
    fn stop_music(&mut self) {}
    fn set_volume(&mut self, _bus: Bus, _volume: f32) {}
    fn volume(&self, _bus: Bus) -> f32 {
        1.0
    }
    fn play_directed(&mut self, id: u32, source: PcmSource, params: PlayParams) {
        let line = format!(
            "play {id} {:?} {} {}",
            params.bus,
            params.volume,
            source.origin_sample()
        );
        self.log.lock().unwrap().push(line);
    }
    fn control_directed(&mut self, id: u32, cmd: DirectedCmd) {
        self.log
            .lock()
            .unwrap()
            .push(format!("control {id} {cmd:?}"));
    }
}

#[test]
fn a_boxed_backend_receives_the_directed_calls() {
    let shared = Shared::default();
    let backend: Box<dyn AudioBackend> = Box::new(shared.clone());
    let mut player = AudioPlayer::new(backend, AudioConfig::default());
    player.play_directed(4, PcmSource::new_at(48_000, 96_000, 4_800), params());
    player.seek_directed(4, 24_000);
    player.stop_directed(4);
    let log = shared.log.lock().unwrap().clone();
    assert_eq!(log.len(), 3, "{log:?}");
    assert_eq!(log[0], "play 4 Music 0.5 4800");
    assert_eq!(log[1], "control 4 Seek(24000)");
    assert_eq!(log[2], "control 4 Stop");
}

/// A backend written before directed audio existed: only the required methods, no directed overrides.
struct Old {
    played: usize,
}

impl AudioBackend for Old {
    fn play_one_shot(
        &mut self,
        _name: &str,
        _sound: &std::sync::Arc<audio::SoundData>,
        _: PlayParams,
    ) {
        self.played += 1;
    }
    fn play_music(&mut self, _name: &str, _sound: &std::sync::Arc<audio::SoundData>, _: f32) {}
    fn stop_music(&mut self) {}
    fn set_volume(&mut self, _bus: Bus, _volume: f32) {}
    fn volume(&self, _bus: Bus) -> f32 {
        1.0
    }
}

#[test]
fn an_old_backend_compiles_and_ignores_directed_calls() {
    let mut backend: Box<dyn AudioBackend> = Box::new(Old { played: 0 });
    backend.play_directed(1, PcmSource::new(48_000, 10), params());
    backend.control_directed(1, DirectedCmd::Pause);
    backend.control_directed(1, DirectedCmd::Stop);
    let mut player = AudioPlayer::new(
        Box::new(Old { played: 0 }) as Box<dyn AudioBackend>,
        AudioConfig::default(),
    );
    player.play_directed(2, PcmSource::new(48_000, 10), params());
    player.stop_directed(2);
    assert_eq!(player.backend().volume(Bus::Master), 1.0);
}
