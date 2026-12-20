//! Checking game shaders on the CPU (render contract, Fixed rule 12 and the WGSL ABI). Nothing here touches a GPU,
//! and no input makes it panic: every problem becomes a [`ShaderError`].

mod front;
mod portable;
mod rules;
mod set;

pub use portable::portable_violations;
pub use rules::MAX_SOURCE_BYTES;
pub use set::{MAX_SHADERS, ShaderSet, ShaderState};

use game::render::ShaderKind;
use std::fmt;

/// Which check refused a shader.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShaderErrorKind {
    /// The engine's rules: bindings, entry points, reserved names, the required function, the size limit.
    Rules,
    Parse,
    Validate,
    /// Something WebGL2 (GLSL ES 3.00) cannot run.
    Portability,
    Pipeline,
    Unknown,
}

impl ShaderErrorKind {
    /// The word used in messages.
    pub fn word(self) -> &'static str {
        match self {
            ShaderErrorKind::Rules => "rules",
            ShaderErrorKind::Parse => "parse",
            ShaderErrorKind::Validate => "validate",
            ShaderErrorKind::Portability => "portability",
            ShaderErrorKind::Pipeline => "pipeline",
            ShaderErrorKind::Unknown => "unknown",
        }
    }
}

/// One problem with one shader. `line` and `column` are 1-based positions in the game's own file (the column
/// counts bytes, as naga does), or `None` when the problem has no place in that file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShaderError {
    pub shader: String,
    pub kind: ShaderErrorKind,
    pub line: Option<u32>,
    pub column: Option<u32>,
    pub message: String,
}

impl ShaderError {
    pub(crate) fn new(
        shader: &str,
        kind: ShaderErrorKind,
        at: Option<(u32, u32)>,
        message: String,
    ) -> Self {
        let (shader, (line, column)) = (shader.to_string(), at.unzip());
        ShaderError {
            shader,
            kind,
            line,
            column,
            message,
        }
    }
}

/// `shaders/<shader>.wgsl:<line>:<column>: <kind>: <message>`, leaving out a line or column that is `None`.
impl fmt::Display for ShaderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let at = match (self.line, self.column) {
            (Some(line), Some(column)) => format!(":{line}:{column}"),
            (Some(line), None) => format!(":{line}"),
            _ => String::new(),
        };
        let (shader, kind, message) = (&self.shader, self.kind.word(), &self.message);
        write!(f, "shaders/{shader}.wgsl{at}: {kind}: {message}")
    }
}

impl std::error::Error for ShaderError {}

/// A shader that passed every check, with the module the engine builds pipelines from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckedShader {
    pub name: String,
    pub kind: ShaderKind,
    pub composed: String,
}

const FRAME: &str = include_str!("frame.wgsl");
const MATERIAL: &str = include_str!("material.wgsl");
const POST: &str = include_str!("post.wgsl");

/// The module the engine builds: the game's source, then the prelude, then the entry points (WGSL ABI), so naga's
/// positions inside the game's part are positions in the game's file.
pub fn compose(kind: ShaderKind, wgsl: &str) -> String {
    format!("{wgsl}\n{FRAME}{}", prelude(kind))
}

fn prelude(kind: ShaderKind) -> &'static str {
    match kind {
        ShaderKind::Material => MATERIAL,
        ShaderKind::Post => POST,
    }
}

/// How many lines at the start of `c.composed` are the game's own file, which `compose` puts first.
pub fn own_lines(c: &CheckedShader) -> u32 {
    let tail = 1 + FRAME.len() + prelude(c.kind).len();
    let own = &c.composed[..c.composed.len().saturating_sub(tail)];
    own.lines().count() as u32
}

/// Checks one game shader file: the rules, naga parsing and validation of the composed module, the deny list and
/// the translation to GLSL ES 3.00.
pub fn check(kind: ShaderKind, name: &str, wgsl: &str) -> Result<CheckedShader, ShaderError> {
    rules::check(kind, name, wgsl)?;
    let composed = compose(kind, wgsl);
    let (module, info) = front::parse_and_validate(name, wgsl.len(), &composed)?;
    portable::deny_list(name, wgsl.len(), &composed, &module)?;
    portable::translate(name, &module, &info)?;
    let name = name.to_string();
    Ok(CheckedShader {
        name,
        kind,
        composed,
    })
}
