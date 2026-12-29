//! The tools and preferences saved in a game's folder (contract rules 1, 18, 21 and 24a).

use crate::check::check_name;
use crate::file::{MAX_BYTES, Tool, ToolError};
use crate::files;
use crate::prefs::Prefs;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

/// What went wrong with a saved tool, the preferences or the mailbox.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ToolsError {
    #[error(transparent)]
    Tool(#[from] ToolError),
    #[error(
        "no saved tool is named {0:?}. Give a new one as \"tool\", or the name of one that `list` shows"
    )]
    NoTool(String),
    /// The file or folder at fault, and why.
    #[error("{0}: {1}")]
    File(String, String),
    #[error("{}", no_window(.game, *.saved))]
    NoWindow {
        game: String,
        /// Whether the tool given was saved for the next window.
        saved: bool,
    },
    #[error("several windows are open, so name one as \"window\": {}", .0.join(", "))]
    Windows(Vec<String>),
    #[error(
        "no live window of this tool's game is named {0:?}. Leave \"window\" out, or name one that is live"
    )]
    NotLive(String),
    #[error(
        "no window has been asked for the tool {0:?}. Open it first, and name a \"window\" only if you asked that one"
    )]
    NoResult(String),
}

fn no_window(game: &str, saved: bool) -> String {
    let saved = if saved { "The tool is saved. " } else { "" };
    format!(
        "no window of {game:?} takes tools. {saved}Start a desktop build of the game. Use a debug build or \
         enable the `tuning-tools` feature for release. Set Play::tools and Play::config_file, then open the tool \
         again or press F7"
    )
}

impl ToolsError {
    pub(crate) fn file(what: &str, why: io::Error) -> ToolsError {
        ToolsError::File(what.into(), why.to_string())
    }
}

/// One line of [`Shelf::list`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Listed {
    pub name: String,
    pub title: String,
}

const END: &str = ".tool.json";
const PREFS: &str = "prefs.json";

/// The `tools` folder in `dir`, the folder given to `Play::tools`.
#[derive(Clone, Debug)]
pub struct Shelf {
    dir: PathBuf,
}

impl Shelf {
    pub fn new(dir: &Path) -> Shelf {
        Shelf { dir: dir.into() }
    }

    fn folder(&self, make: bool) -> Result<PathBuf, ToolsError> {
        files::folder(&self.dir, &["tools"], make).map_err(|e| ToolsError::file("tools", e))
    }

    /// Reads and checks the tool saved as `name`.
    pub fn load(&self, name: &str) -> Result<Tool, ToolsError> {
        check_name(name)?;
        let file = format!("{name}{END}");
        let text = files::folder(&self.dir, &["tools"], false)
            .and_then(|folder| files::read(&folder.join(&file), MAX_BYTES));
        match text {
            Ok(text) => Ok(Tool::parse(&text)?),
            Err(e) if e.kind() == ErrorKind::NotFound => Err(ToolsError::NoTool(name.into())),
            Err(e) => Err(ToolsError::file(&file, e)),
        }
    }

    /// Checks `tool` and saves it as `name`, in place of one already there.
    pub fn save(&self, name: &str, tool: &Tool) -> Result<(), ToolsError> {
        check_name(name)?;
        tool.check()?;
        let file = format!("{name}{END}");
        let path = self.folder(true)?.join(&file);
        files::write(&path, &tool.to_json()).map_err(|e| ToolsError::file(&file, e))
    }

    pub fn delete(&self, name: &str) -> Result<(), ToolsError> {
        check_name(name)?;
        let file = format!("{name}{END}");
        let gone = files::folder(&self.dir, &["tools"], false)
            .and_then(|folder| std::fs::remove_file(folder.join(&file)));
        gone.map_err(|e| match e.kind() {
            ErrorKind::NotFound => ToolsError::NoTool(name.into()),
            _ => ToolsError::file(&file, e),
        })
    }

    /// The saved tools of `game`, or of every game, by name. Files that are no tool are left out.
    pub fn list(&self, game: Option<&str>) -> Result<Vec<Listed>, ToolsError> {
        let error = |e| ToolsError::file("tools", e);
        let folder = match files::folder(&self.dir, &["tools"], false) {
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            folder => folder.map_err(error)?,
        };
        let mut list = Vec::new();
        for entry in std::fs::read_dir(folder).map_err(error)?.flatten() {
            let file = entry.file_name();
            let Some(name) = file.to_str().and_then(|file| file.strip_suffix(END)) else {
                continue;
            };
            if let Ok(tool) = self.load(name)
                && game.is_none_or(|game| tool.game == game)
            {
                let (name, title) = (name.into(), tool.title);
                list.push(Listed { name, title });
            }
        }
        list.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(list)
    }

    /// The preferences now, the defaults where there is no file.
    pub fn prefs(&self) -> Result<Prefs, ToolsError> {
        let fields = Value::Object(self.prefs_fields()?);
        Ok(Prefs::parse(&fields.to_string())?)
    }

    /// Puts the fields of the object `fields` into the preferences file, where `null` takes one out, and gives what that
    /// makes. When a field is bad the file stays as it was.
    pub fn set_prefs(&self, fields: &Value) -> Result<Prefs, ToolsError> {
        let Value::Object(fields) = fields else {
            let bad = ToolError::new(None, "prefs", "is not a JSON object");
            return Err(bad.into());
        };
        let mut all = self.prefs_fields()?;
        for (field, value) in fields {
            match value {
                Value::Null => all.remove(field),
                value => all.insert(field.clone(), value.clone()),
            };
        }
        let text = format!("{:#}\n", Value::Object(all));
        let prefs = Prefs::parse(&text)?;
        let path = self.folder(true)?.join(PREFS);
        files::write(&path, &text).map_err(|e| ToolsError::file(PREFS, e))?;
        Ok(prefs)
    }

    fn prefs_fields(&self) -> Result<Map<String, Value>, ToolsError> {
        match read_prefs(&self.dir) {
            Ok(None) => Ok(Map::new()),
            Ok(Some(text)) => serde_json::from_str(&text)
                .map_err(|e| ToolsError::File(PREFS.into(), e.to_string())),
            Err(e) => Err(ToolsError::file(PREFS, e)),
        }
    }
}

/// The text of the preferences file in `dir`, `None` when there is none.
pub(crate) fn read_prefs(dir: &Path) -> io::Result<Option<String>> {
    let text = files::folder(dir, &["tools"], false)
        .and_then(|folder| files::read(&folder.join(PREFS), MAX_BYTES));
    match text {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        text => text.map(Some),
    }
}
