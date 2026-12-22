//! VP-22: clip files are found under the videos roots in a fixed order, and failures are recorded once per clip.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use game::video::{ClipMeta, VideoBus, VideoId};
use runtime::video::{BytesOpener, VideoFailures, VideoStore};
use video::{ClipBytes, FileBytes, VideoError};

fn temp() -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("vp22-{}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn put(root: &Path, content: &[u8]) {
    fs::create_dir_all(root).unwrap();
    fs::write(root.join("a.ogv"), content).unwrap();
}

fn meta(file: &'static str, bytes: u32) -> ClipMeta {
    ClipMeta {
        id: VideoId(0),
        name: "a",
        file,
        width: 16,
        height: 16,
        fps_num: 30,
        fps_den: 1,
        frames: 1,
        audio_rate: 0,
        audio_channels: 0,
        audio_frames: 0,
        bus: VideoBus::Music,
        volume: 255,
        captions: &[],
        license: "CC0",
        attribution: "test",
        sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        bytes,
    }
}

fn read(store: &mut VideoStore) -> Vec<u8> {
    let mut bytes = store.bytes(&meta("a.ogv", 3)).unwrap();
    let mut out = [0u8; 3];
    bytes.read_at(0, &mut out).unwrap();
    out.to_vec()
}

#[test]
fn roots_are_searched_explicit_env_packaged_dev() {
    let dir = temp();
    let (explicit, env) = (dir.join("explicit"), dir.join("env"));
    let exe = dir.join("app/MacOS/game");
    let beside = dir.join("app/MacOS/videos");
    let resources = dir.join("app/Resources/videos");
    let cwd = dir.join("cwd");
    let roots = [&explicit, &env, &beside, &resources, &cwd.join("videos")];
    for (root, tag) in roots.iter().zip([b"exp", b"env", b"sid", b"res", b"dev"]) {
        put(root, tag);
    }
    let mut store = VideoStore::from_sources(Some(env.clone()), Some(&exe), &cwd);
    store.set_dir(&explicit);
    for (root, tag) in roots.iter().zip([b"exp", b"env", b"sid", b"res", b"dev"]) {
        assert_eq!(read(&mut store), tag);
        assert_eq!(store.path_for(&meta("a.ogv", 3)), Some(root.join("a.ogv")));
        fs::remove_file(root.join("a.ogv")).unwrap();
    }
    assert_eq!(store.path_for(&meta("a.ogv", 3)), None);
    let gone = store.bytes(&meta("a.ogv", 3)).unwrap_err();
    assert!(matches!(gone, VideoError::NotFound(_)), "{gone}");
}

#[test]
fn unsafe_names_and_wrong_lengths_are_refused() {
    let dir = temp();
    put(&dir.join("root"), b"abc");
    let mut store = VideoStore::in_dir(dir.join("root"));
    for name in ["../root/a.ogv", "/etc/hosts", ""] {
        assert_eq!(store.path_for(&meta(name, 3)), None);
        let err = store.bytes(&meta(name, 3)).unwrap_err();
        assert!(matches!(err, VideoError::UnsafePath(_)), "{name}: {err}");
    }
    let err = store.bytes(&meta("a.ogv", 4)).unwrap_err();
    assert!(matches!(err, VideoError::Corrupt(_)), "{err}");
    let err = store.bytes(&meta("a.ogv", u32::MAX)).unwrap_err();
    assert!(matches!(err, VideoError::LimitExceeded(_)), "{err}");
    store.verify_hash(&meta("a.ogv", 3)).unwrap();
    put(&dir.join("root"), b"abd");
    let err = store.verify_hash(&meta("a.ogv", 3)).unwrap_err();
    assert!(matches!(err, VideoError::HashMismatch(_)), "{err}");
}

type Seen = Arc<Mutex<Vec<(Option<PathBuf>, u64)>>>;

struct Spy(Seen, PathBuf);

impl BytesOpener for Spy {
    fn open(
        &self,
        _meta: &ClipMeta,
        root: Option<&Path>,
        expected_len: u64,
    ) -> Result<Box<dyn ClipBytes>, VideoError> {
        let root = root.map(Path::to_path_buf);
        self.0.lock().unwrap().push((root, expected_len));
        Ok(Box::new(FileBytes::open(&self.1)?))
    }
}

#[test]
fn an_injected_opener_gets_the_root_and_the_length() {
    let dir = temp();
    put(&dir, b"abc");
    let seen = Seen::default();
    let spy = Spy(seen.clone(), dir.join("a.ogv"));
    let mut store = VideoStore::with_opener(Box::new(spy));
    store.set_dir(&dir);
    store.bytes(&meta("a.ogv", 3)).unwrap();
    store.bytes(&meta("missing.ogv", 3)).unwrap();
    let seen = seen.lock().unwrap();
    assert_eq!(*seen, vec![(Some(dir.clone()), 3), (None, 3)]);
}

#[test]
fn failures_keep_the_first_error_of_each_clip_up_to_sixteen() {
    let mut failures = VideoFailures::new();
    failures.push(VideoId(7), VideoError::UnknownVideo(7).to_string());
    failures.push(VideoId(7), "later".into());
    assert_eq!(failures.get(VideoId(7)), Some("unknown video id 7"));
    assert_eq!(failures.drain().len(), 1);
    failures.push(VideoId(7), "again".into());
    assert!(
        failures.drain().is_empty(),
        "once per run, even when drained"
    );
    for id in 100..120 {
        failures.push(VideoId(id), "x".into());
    }
    assert_eq!(failures.drain().len(), 15);
    assert_eq!(failures.get(VideoId(119)), None);
    failures.clear();
    assert_eq!(failures.get(VideoId(7)), None);
    failures.push(VideoId(7), "new run".into());
    assert_eq!(failures.drain(), vec![(VideoId(7), "new run".to_string())]);
}
