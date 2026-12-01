use agent::{
    AgentError, Command, Engine, ErrorCode, NoProgress, Registry, Response, StepInputs, entry,
};
use game::DrawList;
use std::path::{Path, PathBuf};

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

impl ScratchDir {
    fn new(name: &str) -> ScratchDir {
        let dir = format!("linterna-capture-{}-{name}", std::process::id());
        ScratchDir(std::env::temp_dir().join(dir))
    }
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Opens bots-only Pong and steps it `ticks` ticks.
fn pong_at(e: &mut Engine, ticks: u32) -> String {
    let open = Command::Open {
        game: "pong".into(),
        seed: 1,
        config: None,
        sets: vec!["/p1=\"bot\"".into(), "/p2=\"bot\"".into()],
    };
    let Response::Opened { session, .. } = run(e, open).unwrap() else {
        panic!("expected Opened");
    };
    let step = Command::Step {
        session: session.clone(),
        ticks,
        inputs: StepInputs::default(),
    };
    run(e, step).unwrap();
    session
}

/// The width and height in a PNG file's header, after checking its signature and that the first chunk is IHDR.
fn png_size(path: &Path) -> [u32; 2] {
    let bytes = std::fs::read(path).unwrap();
    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n", "PNG signature");
    assert_eq!(&bytes[12..16], b"IHDR");
    let be = |at: usize| u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap());
    [be(16), be(20)]
}

#[test]
fn capture_writes_a_png_and_describes_it() {
    let mut e = engine();
    let s = pong_at(&mut e, 300);
    let dir = ScratchDir::new("png");
    let cmd = Command::Capture {
        session: s.clone(),
        dir: Some(dir.0.clone()),
        size: [640, 360],
    };
    let Response::Captured {
        path,
        size,
        description,
    } = run(&mut e, cmd).unwrap()
    else {
        panic!("expected Captured");
    };
    assert!(path.is_absolute(), "{}", path.display());
    assert_eq!(path.file_name().unwrap(), format!("{s}-t300.png").as_str());
    assert!(path.starts_with(&dir.0), "{}", path.display());
    assert_eq!(size, [640, 360]);
    assert_eq!(png_size(&path), [640, 360]);
    let mut list = DrawList::default();
    e.session(&s).unwrap().draw(&mut list);
    let count = list.items().len();
    assert!(count > 0);
    assert!(
        description.contains(&format!("{count} draw items")),
        "{description}"
    );
    assert!(description.contains("id 3:"), "{description}");
}

#[test]
fn capture_rejects_a_zero_size() {
    let mut e = engine();
    let s = pong_at(&mut e, 10);
    let dir = ScratchDir::new("zero");
    let cmd = Command::Capture {
        session: s,
        dir: Some(dir.0.clone()),
        size: [0, 360],
    };
    let err = run(&mut e, cmd).unwrap_err();
    assert_eq!(err.code, ErrorCode::Capture, "{err}");
    assert!(!dir.0.exists());
}

#[test]
fn capture_of_an_unknown_session_names_the_open_ones() {
    let mut e = engine();
    let s = pong_at(&mut e, 1);
    let cmd = Command::Capture {
        session: "nope".into(),
        dir: None,
        size: [64, 36],
    };
    let err = run(&mut e, cmd).unwrap_err();
    assert_eq!(err.code, ErrorCode::UnknownSession);
    assert_eq!(err.valid, vec![s]);
}
