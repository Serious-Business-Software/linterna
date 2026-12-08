//! Hot reload of a theme file (Fixed rule 15): a valid edit replaces the theme, an invalid one or a deletion
//! keeps the last good theme. A theme never touches the session.

use super::{Theme, ThemeError};
use game::Atlas;
use std::path::{Path, PathBuf};

/// Watches one theme file by its contents, polled by the host (once a second is plenty).
pub struct ThemeWatch {
    path: PathBuf,
    atlas: Option<&'static Atlas>,
    seen: Option<Vec<u8>>,
    theme: Theme,
}

impl ThemeWatch {
    /// Loads `path` at startup: the default theme and the error when the file is invalid, the default theme
    /// alone when it does not exist yet.
    pub fn new(path: &Path, atlas: Option<&'static Atlas>) -> (ThemeWatch, Option<ThemeError>) {
        let mut watch = ThemeWatch {
            path: path.to_path_buf(),
            atlas,
            seen: None,
            theme: Theme::default(),
        };
        let error = watch.poll().and_then(Result::err);
        (watch, error)
    }

    /// The current theme: the last one that passed.
    pub fn theme(&self) -> &Theme {
        &self.theme
    }

    /// Reads the file again. `None` when its contents are unchanged or it is gone (the theme is kept);
    /// `Some(Ok(()))` when a changed file passed and replaced the theme; `Some(Err(e))` when it failed and the
    /// theme was kept. Each change is reported once.
    pub fn poll(&mut self) -> Option<Result<(), ThemeError>> {
        let bytes = std::fs::read(&self.path).ok()?;
        if self.seen.as_ref() == Some(&bytes) {
            return None;
        }
        let file = self.path.display().to_string();
        let text = String::from_utf8_lossy(&bytes).into_owned();
        self.seen = Some(bytes);
        match Theme::from_json(&file, &text, self.atlas) {
            Ok(theme) => {
                self.theme = theme;
                Some(Ok(()))
            }
            Err(e) => Some(Err(e)),
        }
    }
}
