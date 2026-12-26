//! Regression tests written from bug reports (BR-3): the source of a test file that loads a bundle, steps it to
//! the report tick and asserts a property there, and the writer that puts it and its bundle in a `tests/` folder.

use crate::prelude::*;
use crate::query::Condition;
use crate::repro::BugBundle;
use fixed::StateHash;
#[cfg(feature = "std")]
use std::io::Write;
#[cfg(feature = "std")]
use std::path::{Path, PathBuf};

/// Where generated tests find `hash_at`, `state_at` and `expect`: the facade's re-export of `game::repro`.
pub const FACADE_API: &str = "linterna::repro";

/// What to generate.
pub struct TestSpec<'a> {
    pub bundle: &'a BugBundle,
    /// The game type's path as the package's tests name it, such as `samples::dodge::Dodge`.
    pub game_type: &'a str,
    /// The module path of the repro functions, usually [`FACADE_API`].
    pub api: &'a str,
    /// With a query, one test asserting it at the report tick; without, a pinned hash and an edit-me test.
    pub expect: Option<&'a Condition>,
}

/// The files [`write`] made.
#[cfg(feature = "std")]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Written {
    pub test: PathBuf,
    pub data: PathBuf,
    /// The merged test harness (`tests/suite/main.rs`) the test was added to, if the package has one.
    pub harness: Option<PathBuf>,
}

/// `text` as a Rust identifier: ASCII letters and digits lowercased, anything else `_`, and `g` before a digit.
pub fn ident(text: &str) -> String {
    let mut out: String = text
        .chars()
        .map(|c| match c {
            'a'..='z' | '0'..='9' => c,
            'A'..='Z' => c.to_ascii_lowercase(),
            _ => '_',
        })
        .collect();
    if !out.starts_with(|c: char| c.is_ascii_lowercase() || c == '_') {
        out.insert(0, 'g');
    }
    out
}

/// The query as a test writes it, in the syntax `Condition::parse` reads back.
pub fn query_text(condition: &Condition) -> String {
    format!("{} {} {}", condition.pointer, condition.op, condition.value)
}

const HEAD: &str = "\
//! Regression test for a bug report from @GAME@@VERSION@ at tick @TICK@ (engine @ENGINE@), written by `cargo xtask repro`.
@NOTE@//!
";

const PINNED: &str = "\
//! `@NAME@_reproduces` pins the state hash the report recorded, so it shows the replay still reaches the same
//! state. It changes when the game's behavior does: delete or re-pin it with the fix.
//! `@NAME@_expected_behavior` fails until its failure is replaced with what should be true at tick @TICK@.
@COMMON@
#[test]
fn @NAME@_reproduces() {
    let hash = @API@::hash_at::<Reported>(BUNDLE).unwrap();
    assert_eq!(hash, \"@HASH@\");
}

#[test]
fn @NAME@_expected_behavior() {
    let state = @API@::state_at::<Reported>(BUNDLE).unwrap();
    // Replace this failure with the expected behavior, for example:
    // @API@::expect::<Reported>(BUNDLE, \"/pointer == value\").unwrap_or_else(|e| panic!(\"{e}\"));
    panic!(\"edit this test: assert what should be true at tick @TICK@; the state there is {state}\");
}
";

const EXPECTED: &str = "\
//! `@NAME@_meets_expectation` checks `@QUERY@` at the report tick: it fails while the bug is there and passes
//! once it is fixed.
@COMMON@
#[test]
fn @NAME@_meets_expectation() {
    let query = @QUERY_LITERAL@;
    if let Err(e) = @API@::expect::<Reported>(BUNDLE, query) {
        panic!(\"{e}\");
    }
}
";

const COMMON: &str = "
type Reported = @TYPE@;

const BUNDLE: &str = include_str!(\"data/@STEM@.json\");
";

/// The test file's source for `spec`, its bundle at `data/<stem>.json` beside it.
pub fn source(spec: &TestSpec, stem: &str) -> String {
    let b = spec.bundle;
    let one_line = |s: &str| {
        s.chars()
            .map(|c| if shown(c) { c } else { ' ' })
            .collect::<String>()
    };
    let note = match &b.note {
        Some(n) => format!("//! Note: {}\n", one_line(n)),
        None => String::new(),
    };
    let version = match b.game_version.as_str() {
        "" => String::new(),
        v => format!(" {}", one_line(v)),
    };
    let query = spec.expect.map(query_text).unwrap_or_default();
    let body = if spec.expect.is_some() {
        EXPECTED
    } else {
        PINNED
    };
    let text = format!("{HEAD}{body}").replace("@COMMON@", COMMON);
    let values = [
        ("NOTE", note),
        ("VERSION", version),
        ("GAME", one_line(&b.game)),
        (
            "ENGINE",
            match b.engine_version.as_str() {
                "" => "version unknown".to_string(),
                v => one_line(v),
            },
        ),
        ("NAME", format!("{}_t{}", ident(&b.game), b.tick)),
        ("TICK", b.tick.to_string()),
        (
            "HASH",
            StateHash::from_hex(&b.hash).map_or_else(|| one_line(&b.hash), |h| h.to_hex()),
        ),
        ("TYPE", spec.game_type.to_string()),
        ("API", spec.api.to_string()),
        ("STEM", stem.to_string()),
        ("QUERY_LITERAL", format!("{query:?}")),
        ("QUERY", one_line(&query)),
    ];
    fill(&text, &values)
}

/// Whether `c` may appear in a generated comment: not a control character, and not one of the Unicode marks
/// that reorder text (rustc refuses those in comments).
fn shown(c: char) -> bool {
    !c.is_control()
        && !matches!(c, '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

/// Replaces each `@KEY@` in `template` with its value in one pass, so a value is never read as a marker.
fn fill(template: &str, values: &[(&str, String)]) -> String {
    let mut out = String::new();
    let mut rest = template;
    while let Some(at) = rest.find('@') {
        out.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        let found = after.find('@').and_then(|end| {
            let value = values.iter().find(|(key, _)| *key == &after[..end]);
            value.map(|(_, value)| (end, value))
        });
        match found {
            Some((end, value)) => {
                out.push_str(value);
                rest = &after[end + 1..];
            }
            None => {
                out.push('@');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Writes the test and its bundle into `tests_dir` as `bug_<game>_t<tick>.rs` and `data/bug_<game>_t<tick>.json`,
/// with `_2`, `_3`, ... when either name is taken; never overwrites a file. A merged harness at
/// `tests_dir/suite/main.rs` gets the test's `#[path]` and `mod` lines appended.
#[cfg(feature = "std")]
pub fn write(tests_dir: &Path, spec: &TestSpec) -> std::io::Result<Written> {
    let base = format!("bug_{}_t{}", ident(&spec.bundle.game), spec.bundle.tick);
    let data_dir = tests_dir.join("data");
    std::fs::create_dir_all(&data_dir)?;
    let free = |stem: &str| {
        !tests_dir.join(format!("{stem}.rs")).exists()
            && !data_dir.join(format!("{stem}.json")).exists()
    };
    let stem = (1..)
        .map(|n| match n {
            1 => base.clone(),
            n => format!("{base}_{n}"),
        })
        .find(|stem| free(stem))
        .unwrap_or(base);
    let new_file = |path: &Path, text: &str| {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)?;
        file.write_all(text.as_bytes()).inspect_err(|_| {
            let _ = std::fs::remove_file(path);
        })
    };
    let data = data_dir.join(format!("{stem}.json"));
    new_file(&data, &spec.bundle.to_json())?;
    let test = tests_dir.join(format!("{stem}.rs"));
    if let Err(e) = new_file(&test, &source(spec, &stem)) {
        let _ = std::fs::remove_file(&data);
        return Err(e);
    }
    let harness = tests_dir.join("suite/main.rs");
    let harness = match harness.is_file() {
        true => {
            let added = format!("#[path = \"../{stem}.rs\"]\nmod {stem};\n");
            let temp = harness.with_file_name(format!(".main.rs.{stem}.tmp"));
            let updated = std::fs::read_to_string(&harness).and_then(|mut text| {
                if !text.is_empty() && !text.ends_with('\n') {
                    text.push('\n');
                }
                text.push_str(&added);
                new_file(&temp, &text)?;
                std::fs::rename(&temp, &harness).inspect_err(|_| {
                    let _ = std::fs::remove_file(&temp);
                })
            });
            if let Err(e) = updated {
                let _ = std::fs::remove_file(&test);
                let _ = std::fs::remove_file(&data);
                return Err(e);
            }
            Some(harness)
        }
        false => None,
    };
    Ok(Written {
        test,
        data,
        harness,
    })
}
