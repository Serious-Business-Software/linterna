//! naga parsing and validation of a composed shader. The game's source comes first, so a position inside its
//! first `game_len` bytes is a position in the game's own file; one in the prelude or entry points has none.

use super::rules::position;
use super::{ShaderError, ShaderErrorKind};
use naga::valid::{Capabilities, ModuleInfo, ValidationFlags, Validator};
use naga::{Module, Span};

pub(crate) fn place(composed: &str, game_len: usize, span: Span) -> Option<(u32, u32)> {
    let start = span.to_range()?.start;
    (start < game_len).then(|| position(composed, start))
}

/// An error and the errors it wraps, outermost first.
fn chain(e: &dyn std::error::Error) -> String {
    let mut text = e.to_string();
    let mut source = e.source();
    while let Some(s) = source {
        text = format!("{text}: {s}");
        source = s.source();
    }
    text
}

/// Parses and validates with only the capabilities every target has.
pub(crate) fn parse_and_validate(
    name: &str,
    game_len: usize,
    composed: &str,
) -> Result<(Module, ModuleInfo), ShaderError> {
    let module = naga::front::wgsl::parse_str(composed).map_err(|e| {
        let at = e
            .labels()
            .next()
            .and_then(|(span, _)| place(composed, game_len, span));
        ShaderError::new(name, ShaderErrorKind::Parse, at, e.message().to_string())
    })?;
    let mut validator = Validator::new(ValidationFlags::all(), Capabilities::empty());
    let info = validator.validate(&module).map_err(|e| {
        // The last span is the innermost and most precise one.
        let at = e
            .spans()
            .filter_map(|(span, _)| place(composed, game_len, *span))
            .last();
        ShaderError::new(name, ShaderErrorKind::Validate, at, chain(e.as_inner()))
    })?;
    Ok((module, info))
}
