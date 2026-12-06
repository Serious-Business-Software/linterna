use agent::{
    AgentError, Command, Engine, ErrorCode, NoProgress, Registry, Response, StepInputs, entry,
};
use std::path::{Path, PathBuf};

fn registry() -> Registry {
    Registry {
        entries: vec![entry::<pong::Pong>(
            include_str!("../../pong/pong.json"),
            "Pong",
        )],
    }
}

fn run(e: &mut Engine, cmd: Command) -> Result<Response, AgentError> {
    e.execute(cmd, &NoProgress)
}

/// A scratch directory that is removed with everything in it when dropped, even if the test panics.
struct ScratchDir(PathBuf);

impl ScratchDir {
    fn new(name: &str) -> ScratchDir {
        let dir =
            std::env::temp_dir().join(format!("linterna-harden-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        ScratchDir(dir.canonicalize().unwrap())
    }
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// An engine rooted at `root` with one bots-only Pong session `s1` stepped 30 ticks.
fn rooted(root: &Path) -> Engine {
    let mut e = Engine::with_root(registry(), root).unwrap();
    let open = Command::Open {
        game: "pong".into(),
        seed: 1,
        config: None,
        sets: vec!["/p1=\"bot\"".into(), "/p2=\"bot\"".into()],
    };
    run(&mut e, open).unwrap();
    let step = Command::Step {
        session: "s1".into(),
        ticks: 30,
        inputs: StepInputs::default(),
    };
    run(&mut e, step).unwrap();
    e
}

/// The temporary name a write to `path` goes through from this process.
fn temp_for(path: &Path) -> PathBuf {
    let name = path.file_name().unwrap().to_string_lossy();
    path.with_file_name(format!(".{name}.{}.tmp", std::process::id()))
}

#[test]
fn save_never_follows_a_planted_temporary_file() {
    let root = ScratchDir::new("save-temp");
    let outside = ScratchDir::new("save-temp-target");
    let victim = outside.0.join("victim.txt");
    std::fs::write(&victim, "precious").unwrap();
    let target = root.0.join("r.json");
    std::os::unix::fs::symlink(&victim, temp_for(&target)).unwrap();
    let mut e = rooted(&root.0);
    let save = Command::Save {
        session: "s1".into(),
        path: "r.json".into(),
    };
    let err = run(&mut e, save).unwrap_err();
    assert_eq!(err.code, ErrorCode::Io, "{err}");
    assert_eq!(std::fs::read_to_string(&victim).unwrap(), "precious");
    assert!(!target.exists());
}

#[test]
fn the_temp_directory_is_not_a_capture_directory() {
    let root = ScratchDir::new("no-temp");
    let mut e = rooted(&root.0);
    let captures = std::env::temp_dir().join("linterna-captures");
    let save = Command::Save {
        session: "s1".into(),
        path: captures.join(format!("linterna-harden-{}.json", std::process::id())),
    };
    let err = run(&mut e, save).unwrap_err();
    assert_eq!(err.code, ErrorCode::Path, "{err}");
    assert_eq!(err.valid, vec![root.0.display().to_string()], "{err}");
    let capture = Command::Capture {
        session: "s1".into(),
        dir: Some(captures),
        size: [64, 36],
    };
    assert_eq!(run(&mut e, capture).unwrap_err().code, ErrorCode::Path);
}

#[test]
fn a_default_capture_lands_owner_only_inside_the_root() {
    use std::os::unix::fs::PermissionsExt;
    let root = ScratchDir::new("default-capture");
    let mut e = rooted(&root.0);
    let capture = Command::Capture {
        session: "s1".into(),
        dir: None,
        size: [64, 36],
    };
    let Response::Captured { path, .. } = run(&mut e, capture).unwrap() else {
        panic!("expected Captured");
    };
    assert_eq!(path, root.0.join(".linterna/captures/s1-t30.png"));
    for dir in [".linterna", ".linterna/captures"] {
        let mode = std::fs::metadata(root.0.join(dir))
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o700, "{dir}: {mode:o}");
    }
}

#[test]
fn capture_never_follows_a_planted_temporary_file() {
    let root = ScratchDir::new("png-temp");
    let outside = ScratchDir::new("png-temp-target");
    let victim = outside.0.join("victim.txt");
    std::fs::write(&victim, "precious").unwrap();
    std::fs::create_dir(root.0.join("shots")).unwrap();
    let target = root.0.join("shots").join("s1-t30.png");
    std::os::unix::fs::symlink(&victim, temp_for(&target)).unwrap();
    let mut e = rooted(&root.0);
    let capture = Command::Capture {
        session: "s1".into(),
        dir: Some("shots".into()),
        size: [64, 36],
    };
    let err = run(&mut e, capture).unwrap_err();
    assert_eq!(err.code, ErrorCode::Io, "{err}");
    assert_eq!(std::fs::read_to_string(&victim).unwrap(), "precious");
    assert!(!target.exists());
}

#[test]
fn a_capture_into_the_root_writes_the_png_by_rename() {
    let root = ScratchDir::new("png-ok");
    let mut e = rooted(&root.0);
    let capture = Command::Capture {
        session: "s1".into(),
        dir: Some("shots/new".into()),
        size: [64, 36],
    };
    let Response::Captured { path, .. } = run(&mut e, capture).unwrap() else {
        panic!("expected Captured");
    };
    assert_eq!(path, root.0.join("shots/new/s1-t30.png"));
    let bytes = std::fs::read(&path).unwrap();
    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
    let names: Vec<_> = std::fs::read_dir(root.0.join("shots/new"))
        .unwrap()
        .map(|f| f.unwrap().file_name())
        .collect();
    assert_eq!(
        names.len(),
        1,
        "no temporary file is left behind: {names:?}"
    );
}
