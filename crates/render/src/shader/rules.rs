//! The engine's rules for a game shader file, checked on its tokens before naga parses it (Fixed rule 12). The lexer
//! follows naga's blank space, comment ends and nested block comments, so no code naga sees can hide from them.

use super::{ShaderError, ShaderErrorKind};
use game::render::ShaderKind;

/// The largest game shader file, in bytes.
pub const MAX_SOURCE_BYTES: usize = 64 * 1024;

const ATTRIBUTES: &str = "group binding vertex fragment compute workgroup_size";
const SHARED: &str = "LnFrame ln_frame ln_param ln_extra0 ln_extra1";
const DECLARES: &str = "fn struct alias const let";

fn listed(list: &str, word: &str) -> bool {
    list.split(' ').any(|w| w == word)
}

struct Token<'a> {
    text: &'a str,
    offset: usize,
}

fn is_blank(c: char) -> bool {
    is_comment_end(c) || matches!(c, ' ' | '\t' | '\u{200e}' | '\u{200f}')
}

fn is_comment_end(c: char) -> bool {
    matches!(c, '\n'..='\r' | '\u{85}' | '\u{2028}' | '\u{2029}')
}

fn is_word(c: char) -> bool {
    c == '_' || c.is_ascii_alphanumeric() || (!c.is_ascii() && !is_blank(c))
}

/// Words and single punctuation characters (`->` is one token), with comments and blank space removed.
fn tokens(src: &str) -> Vec<Token<'_>> {
    let mut out = Vec::new();
    let mut rest = src;
    while let Some(c) = rest.chars().next() {
        let offset = src.len() - rest.len();
        let (len, keep) = if is_blank(c) {
            (c.len_utf8(), false)
        } else if rest.starts_with("//") {
            (rest.find(is_comment_end).unwrap_or(rest.len()), false)
        } else if rest.starts_with("/*") {
            (block_comment(rest), false)
        } else if c.is_ascii_digit() {
            // A number keeps its fraction, so `1.5h` is one token.
            let end = rest.find(|c| !is_word(c) && c != '.');
            (end.unwrap_or(rest.len()), true)
        } else if is_word(c) {
            (rest.find(|c| !is_word(c)).unwrap_or(rest.len()), true)
        } else if rest.starts_with("->") {
            (2, true)
        } else {
            (c.len_utf8(), true)
        };
        let (text, after) = rest.split_at(len);
        if keep {
            out.push(Token { text, offset });
        }
        rest = after;
    }
    out
}

/// The length of the nested block comment at the start of `s`, or all of `s` when it never ends.
fn block_comment(s: &str) -> usize {
    let (b, mut depth, mut i) = (s.as_bytes(), 0usize, 0usize);
    while i < b.len() {
        if b[i..].starts_with(b"/*") {
            (depth, i) = (depth + 1, i + 2);
        } else if b[i..].starts_with(b"*/") {
            (depth, i) = (depth - 1, i + 2);
            if depth == 0 {
                return i;
            }
        } else {
            i += 1;
        }
    }
    b.len()
}

/// naga's position rule: lines counted by `\n`, the column in bytes, both from 1.
pub(crate) fn position(src: &str, offset: usize) -> (u32, u32) {
    let prefix = &src[..offset];
    let line = prefix.matches('\n').count() + 1;
    let start = prefix.rfind('\n').map_or(0, |p| p + 1);
    (line as u32, (offset - start + 1) as u32)
}

fn reserved(word: &str) -> bool {
    word.starts_with("ln_") || word.starts_with("Ln")
}

/// The required function, its input type and the kind's own public prelude names.
fn names(kind: ShaderKind) -> (&'static str, &'static str, &'static str) {
    match kind {
        ShaderKind::Material => (
            "material",
            "LnMaterialIn",
            "LnMaterialIn ln_sprite ln_sprite_at",
        ),
        ShaderKind::Post => ("post", "LnPostIn", "LnPostIn ln_source ln_source_px"),
    }
}

/// The token a `var` at `t[0]` declares, after any `<address space>`.
fn var_name<'a, 'b>(t: &'b [Token<'a>]) -> Option<&'b Token<'a>> {
    match t.get(1)?.text {
        "<" => t.get(t.iter().position(|w| w.text == ">")? + 1),
        _ => t.get(1),
    }
}

/// Whether `t` starts with `( <name> : <input> [,] ) -> vec4<f32> {` (or `vec4f`).
fn exact_signature(t: &[Token<'_>], input: &str) -> bool {
    let text: Vec<&str> = t.iter().take(12).map(|t| t.text).collect();
    let word = |s: &str| s.starts_with(|c: char| c == '_' || c.is_alphabetic());
    let rest = match text.as_slice() {
        ["(", name, ":", ty, rest @ ..] if word(name) && *ty == input => rest,
        _ => return false,
    };
    let rest = rest.strip_prefix(&[","][..]).unwrap_or(rest);
    let vec4 = [")", "->", "vec4", "<", "f32", ">", "{"];
    rest.starts_with(&[")", "->", "vec4f", "{"]) || rest.starts_with(&vec4)
}

const HALF: &str =
    "f16 vec2h vec3h vec4h mat2x2h mat2x3h mat2x4h mat3x2h mat3x3h mat3x4h mat4x2h mat4x3h mat4x4h";

/// 16-bit floats (the types and `h` literals), atomics and subgroup built-ins, none of which WebGL2 has. naga would
/// refuse them as parse or validation errors, or not at all; the portable profile names them here, with positions.
fn not_portable(word: &str) -> bool {
    let then_upper = |p: &str| {
        word.strip_prefix(p)
            .is_some_and(|r| r.starts_with(|c: char| c.is_ascii_uppercase()))
    };
    let literal = word.starts_with(|c: char| c.is_ascii_digit()) && word.ends_with('h');
    listed(HALF, word)
        || literal
        || word == "atomic"
        || then_upper("atomic")
        || then_upper("subgroup")
        || word.starts_with("quadBroadcast")
        || word.starts_with("quadSwap")
}

fn reserved_message(word: &str) -> String {
    format!("`{word}` is reserved: names starting `ln_` or `Ln` belong to the engine")
}

/// The first rule the tokens break: where (`None` for the whole file) and what.
fn first_break(
    kind: ShaderKind,
    t: &[Token<'_>],
) -> Option<(Option<usize>, ShaderErrorKind, String)> {
    let (function, input, own) = names(kind);
    let mut found = false;
    for (i, tok) in t.iter().enumerate() {
        let prev = i.checked_sub(1).map(|p| t[p].text);
        let next = t.get(i + 1).map_or("", |n| n.text);
        let message = match tok.text {
            "@" if listed(ATTRIBUTES, next) => {
                format!("`@{next}` is not allowed: the engine owns bindings and entry points")
            }
            "override" => "`override` is not allowed".to_string(),
            "enable" => "`enable` directives are not allowed".to_string(),
            "var" if next == "<" && t.get(i + 2).is_some_and(|w| w.text == "workgroup") => {
                "`var<workgroup>` is not allowed".to_string()
            }
            "var" if next == "<" && t.get(i + 2).is_some_and(|w| w.text == "storage") => {
                let message = "storage buffers are not available in WebGL2 (GLSL ES 3.00)";
                return Some((
                    Some(tok.offset),
                    ShaderErrorKind::Portability,
                    message.to_string(),
                ));
            }
            "var" => match var_name(&t[i..]).filter(|v| reserved(v.text)) {
                Some(v) => {
                    return Some((
                        Some(v.offset),
                        ShaderErrorKind::Rules,
                        reserved_message(v.text),
                    ));
                }
                None => continue,
            },
            "fn" if next == function => {
                found = true;
                if exact_signature(&t[i + 2..], input) {
                    continue;
                }
                format!("`{function}` must be `fn {function}(i: {input}) -> vec4<f32>`")
            }
            word if not_portable(word) => {
                let message = format!("`{word}` is not available in WebGL2 (GLSL ES 3.00)");
                return Some((Some(tok.offset), ShaderErrorKind::Portability, message));
            }
            word if reserved(word) => {
                if prev.is_some_and(|p| listed(DECLARES, p)) || next == ":" {
                    reserved_message(word)
                } else if !listed(SHARED, word) && !listed(own, word) {
                    format!("`{word}` is not part of the prelude for this kind of shader")
                } else {
                    continue;
                }
            }
            _ => continue,
        };
        return Some((Some(tok.offset), ShaderErrorKind::Rules, message));
    }
    let missing = format!("missing `fn {function}(i: {input}) -> vec4<f32>`");
    (!found).then_some((None, ShaderErrorKind::Rules, missing))
}

/// The first rule `src` breaks, if any.
pub(crate) fn check(kind: ShaderKind, name: &str, src: &str) -> Result<(), ShaderError> {
    let broken = if src.len() > MAX_SOURCE_BYTES {
        let size = src.len();
        let message = format!("the file is {size} bytes; the limit is {MAX_SOURCE_BYTES}");
        Some((None, ShaderErrorKind::Rules, message))
    } else {
        first_break(kind, &tokens(src))
    };
    match broken {
        Some((offset, kind, message)) => {
            let at = offset.map(|o| position(src, o));
            Err(ShaderError::new(name, kind, at, message))
        }
        None => Ok(()),
    }
}
