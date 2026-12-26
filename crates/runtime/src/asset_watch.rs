//! Hot reload of a game's images and sounds while it plays, for development. An [`AssetWatch`] watches a game's
//! crate folder: the atlas pages `cargo xtask assets` packs into `packed/page-N.png` or `.bits`, and each sound file its audio
//! config names. Each poll reports what changed since the last one, and the runner swaps the new bytes in between
//! frames. Like the shader watch it never touches the session: only pixels and sound change.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// What one poll found changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AssetEvent {
    /// A page changed: every watched page's bytes, in page order.
    Pages(Vec<Vec<u8>>),
    /// A page changed but could not be read, with the reason; the pages drawing now stay.
    PagesUnreadable(String),
    /// The sound file `name` changed and now holds `bytes`.
    Sound { name: String, bytes: Vec<u8> },
    /// The sound file `name` changed but could not be read; the loaded sound stays.
    SoundUnreadable { name: String, message: String },
}

/// A file's length and modification time, read without opening it, so an unchanged file costs one `stat`.
type Stamp = Option<(u64, Option<SystemTime>)>;

/// One watched file: its path, its stamp and what it held when last read.
#[derive(Clone, Debug)]
struct Watched {
    path: PathBuf,
    stamp: Stamp,
    held: Result<Vec<u8>, String>,
}

impl Watched {
    fn new(path: PathBuf) -> Watched {
        let (stamp, held) = (stamp(&path), read(&path));
        Watched { path, stamp, held }
    }

    /// Reads the file again if its stamp moved; true when what it holds changed.
    fn refresh(&mut self) -> bool {
        let now = stamp(&self.path);
        if now == self.stamp {
            return false;
        }
        self.stamp = now;
        let held = read(&self.path);
        let changed = held != self.held;
        self.held = held;
        changed
    }
}

/// Watches a game's crate folder for changed atlas pages and sound files.
#[derive(Clone, Debug)]
pub struct AssetWatch {
    dir: PathBuf,
    /// Each sound's name and file, relative to `dir`, sorted by name.
    sound_paths: Vec<(String, String)>,
    /// Filled by the first poll: the pages then present, from `page-0.png` on, and every sound.
    pages: Vec<Watched>,
    sounds: Vec<(String, Watched)>,
    started: bool,
}

impl AssetWatch {
    /// Watches `dir` for its packed pages and for `sounds`, each a sound's name and its file relative to `dir` (an
    /// audio config's `sounds`). Nothing is read until the first poll.
    pub fn new(dir: PathBuf, sounds: impl IntoIterator<Item = (String, String)>) -> AssetWatch {
        let mut sound_paths: Vec<(String, String)> = sounds.into_iter().collect();
        sound_paths.sort();
        sound_paths.dedup_by(|a, b| a.0 == b.0);
        AssetWatch {
            dir,
            sound_paths,
            pages: Vec::new(),
            sounds: Vec::new(),
            started: false,
        }
    }

    /// The folder being watched.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// What changed since the last poll: at most one pages event, then one event per changed sound, by name. The
    /// first poll records what the files hold and reports nothing; the pages watched are those present then, so a
    /// repack that adds a page needs a rebuild.
    pub fn poll(&mut self) -> Vec<AssetEvent> {
        if !self.started {
            self.started = true;
            let packed = self.dir.join("packed");
            let page = |n: usize| {
                let forms = ["png", "bits"].map(|form| packed.join(format!("page-{n}.{form}")));
                forms.into_iter().find(|path| path.is_file())
            };
            self.pages = (0..).map_while(page).map(Watched::new).collect();
            let sounds = self.sound_paths.iter();
            let sounds = sounds.map(|(name, rel)| (name.clone(), Watched::new(self.dir.join(rel))));
            self.sounds = sounds.collect();
            return Vec::new();
        }
        let mut events = Vec::new();
        let mut changed = false;
        for page in &mut self.pages {
            changed |= page.refresh();
        }
        if changed {
            let pages: Result<Vec<Vec<u8>>, String> =
                self.pages.iter().map(|p| p.held.clone()).collect();
            events.push(match pages {
                Ok(pages) => AssetEvent::Pages(pages),
                Err(message) => AssetEvent::PagesUnreadable(message),
            });
        }
        for (name, sound) in &mut self.sounds {
            if sound.refresh() {
                events.push(match &sound.held {
                    Ok(bytes) => AssetEvent::Sound {
                        name: name.clone(),
                        bytes: bytes.clone(),
                    },
                    Err(message) => AssetEvent::SoundUnreadable {
                        name: name.clone(),
                        message: message.clone(),
                    },
                });
            }
        }
        events
    }
}

fn stamp(path: &Path) -> Stamp {
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.len(), meta.modified().ok()))
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))
}
