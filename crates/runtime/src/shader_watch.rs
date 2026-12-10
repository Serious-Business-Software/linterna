//! Hot reload of a game's shaders while it plays (render contract, Fixed rule 15). A [`ShaderWatch`] reads
//! `<dir>/<name>.wgsl` for every shader the game registers, and each time one changes it replaces, keeps or reverts
//! that shader in a [`ShaderSet`] between frames. It never touches the session: only pixels change.

use game::render::ShaderSource;
use render::shader::{ShaderError, ShaderErrorKind, ShaderSet};
use std::path::PathBuf;

/// What one poll did to one shader.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShaderEvent {
    /// The file changed and passed every check; the shader draws with it from the next frame.
    Replaced(String),
    /// The file changed and failed a check; the previous version keeps drawing.
    Rejected(ShaderError),
    /// The file was deleted; the shader is back to the source the game embeds.
    Reverted(String),
}

/// What a shader's file held when it was last read.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Seen {
    Missing,
    Text(String),
    /// Bytes that are not UTF-8 text, or a file that cannot be read, with the reason.
    Unreadable(String),
}

/// Watches a folder of WGSL files, one per registered shader, named as the game names them.
#[derive(Clone, Debug)]
pub struct ShaderWatch {
    dir: PathBuf,
    /// Each registered name with its embedded source and its file as last read, sorted by name.
    shaders: Vec<(String, &'static str, Seen)>,
}

impl ShaderWatch {
    /// Watches `dir` for `sources`. Nothing is read until the first poll, which applies any file that differs from
    /// the embedded source; a file equal to it changes nothing.
    pub fn new(dir: PathBuf, sources: &[ShaderSource]) -> ShaderWatch {
        let mut shaders: Vec<(String, &'static str, Seen)> = Vec::new();
        for s in sources {
            shaders.retain(|(name, ..)| name != s.name);
            shaders.push((s.name.to_string(), s.wgsl, Seen::Missing));
        }
        shaders.sort_by(|a, b| a.0.cmp(&b.0));
        ShaderWatch { dir, shaders }
    }

    /// The folder being watched.
    pub fn dir(&self) -> &std::path::Path {
        &self.dir
    }

    /// Reads every shader's file and applies each change to `shaders`: a passing edit replaces the shader, a
    /// failing one is rejected and the previous version kept, and a deleted file reverts to the embedded source.
    /// A file that has not changed since the last poll is not checked again, so each change is reported once.
    pub fn poll(&mut self, shaders: &mut ShaderSet) -> Vec<ShaderEvent> {
        let mut events = Vec::new();
        for (name, embedded, seen) in &mut self.shaders {
            let now = read(&self.dir.join(format!("{name}.wgsl")));
            if now == *seen {
                continue;
            }
            let before = std::mem::replace(seen, now.clone());
            match now {
                Seen::Missing => {
                    shaders.revert(name);
                    events.push(ShaderEvent::Reverted(name.clone()));
                }
                // The first sight of a file that matches the embedded source changes nothing.
                Seen::Text(text) if before == Seen::Missing && text == *embedded => {}
                Seen::Text(text) => match shaders.replace(name, text) {
                    Ok(()) => events.push(ShaderEvent::Replaced(name.clone())),
                    Err(e) => events.push(ShaderEvent::Rejected(e)),
                },
                Seen::Unreadable(message) => events.push(ShaderEvent::Rejected(ShaderError {
                    shader: name.clone(),
                    kind: ShaderErrorKind::Parse,
                    line: None,
                    column: None,
                    message,
                })),
            }
        }
        events
    }
}

fn read(path: &std::path::Path) -> Seen {
    match std::fs::read(path) {
        Ok(bytes) => match String::from_utf8(bytes) {
            Ok(text) => Seen::Text(text),
            Err(_) => Seen::Unreadable("the file is not UTF-8 text".into()),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Seen::Missing,
        Err(e) => Seen::Unreadable(format!("cannot read {}: {e}", path.display())),
    }
}
