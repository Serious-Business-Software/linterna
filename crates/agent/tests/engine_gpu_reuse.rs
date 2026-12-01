use agent::{AgentError, Command, Engine, NoProgress, Registry, Response, StepInputs, entry};
use std::path::PathBuf;

fn engine() -> Engine {
    Engine::new(Registry {
        entries: vec![entry::<pong::Pong>(
            include_str!("../../pong/pong.json"),
            "Pong",
        )],
    })
}

fn run(e: &mut Engine, cmd: Command) -> Result<Response, AgentError> {
    e.execute(cmd, &NoProgress)
}

/// A scratch directory that is removed with everything in it when dropped, even if the test panics.
struct ScratchDir(PathBuf);

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn the_gpu_is_opened_on_the_first_capture_and_kept() {
    let mut e = engine();
    assert!(!e.has_gpu());
    let open = Command::Open {
        game: "pong".into(),
        seed: 1,
        config: None,
        sets: Vec::new(),
    };
    let Response::Opened { session, .. } = run(&mut e, open).unwrap() else {
        panic!("expected Opened");
    };
    let step = Command::Step {
        session: session.clone(),
        ticks: 5,
        inputs: StepInputs::default(),
    };
    run(&mut e, step).unwrap();
    assert!(!e.has_gpu(), "only a capture opens the GPU");
    let dir = ScratchDir(std::env::temp_dir().join(format!("linterna-gpu-{}", std::process::id())));
    for size in [[64, 36], [32, 18]] {
        let cmd = Command::Capture {
            session: session.clone(),
            dir: Some(dir.0.clone()),
            size,
        };
        let Response::Captured { size: got, .. } = run(&mut e, cmd).unwrap() else {
            panic!("expected Captured");
        };
        assert_eq!(got, size);
        assert!(e.has_gpu());
    }
}
