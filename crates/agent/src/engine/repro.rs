//! The `repro` command (BR-7): a bug report to a regression test in one call.

use super::{Engine, error, io_error};
use crate::registry::session_error;
use crate::{AgentError, ErrorCode, Response};
use game::query::Condition;
use game::regression::{FACADE_API, TestSpec};
use game::repro::{BugBundle, Check, ReproError};
use std::path::{Path, PathBuf};

fn repro_error(e: ReproError) -> AgentError {
    match e {
        ReproError::Bundle(e) => session_error(e),
        ReproError::Query(e) => error(ErrorCode::BadInputs, e.to_string()),
        e @ ReproError::Unmet { .. } => error(ErrorCode::Replay, e.to_string()),
        e @ ReproError::Never { .. } => error(ErrorCode::BadInputs, e.to_string()),
    }
}

/// Why cargo would not build a test in `tests`, if it would not: it must be a package's `tests/` folder, and the
/// package must depend on the `linterna` facade, which generated tests call.
fn package_warning(tests: &Path) -> Option<String> {
    let manifest = tests.parent().map(|p| p.join("Cargo.toml"));
    let text = manifest.and_then(|m| std::fs::read_to_string(m).ok());
    let (mut package, mut facade, mut table) = (false, false, String::new());
    for line in text.as_deref().unwrap_or_default().lines() {
        let line = line.split('#').next().unwrap_or_default().trim();
        if let Some(header) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            table = header.trim().replace([' ', '"'], "");
            package |= table == "package";
            facade |= table
                .strip_suffix(".linterna")
                .is_some_and(dependency_table);
            continue;
        }
        let key = |name: &str| {
            [name.to_string(), format!("\"{name}\"")].iter().any(|k| {
                line.strip_prefix(k.as_str())
                    .is_some_and(|rest| rest.trim_start().starts_with(['=', '.']))
            })
        };
        let named_linterna = line
            .split_once('=')
            .is_some_and(|(_, v)| v.trim() == "\"linterna\"");
        facade |= (dependency_table(&table) && key("linterna"))
            || (table == "package" && key("name") && named_linterna);
    }
    match (package, facade) {
        (false, _) => Some(
            "the tests folder is not the tests/ folder of a package, so cargo will not build the test there"
                .to_string(),
        ),
        (true, true) => None,
        (true, false) => Some(
            "the package of the tests folder does not depend on the linterna facade, which the test calls; add \
             linterna as a dev-dependency"
                .to_string(),
        ),
    }
}

/// Whether `table` (a header with spaces and quotes removed) lists dependencies.
fn dependency_table(table: &str) -> bool {
    let kind = |t: &str| t == "dependencies" || t == "dev-dependencies";
    kind(table)
        || table
            .strip_prefix("target.")
            .and_then(|t| t.rsplit_once('.'))
            .is_some_and(|(_, k)| kind(k))
}

/// `path` relative to `folder`, so the message reads the same whatever the root is.
fn within(path: &Path, folder: &Path) -> String {
    path.strip_prefix(folder)
        .unwrap_or(path)
        .display()
        .to_string()
}

impl Engine {
    /// Checks the report at `path` (a bundle, or a report folder holding one) and writes its test into `tests`.
    pub(super) fn repro(
        &self,
        path: &Path,
        tests: Option<PathBuf>,
        expect: Option<&str>,
    ) -> Result<Response, AgentError> {
        let mut file = self.resolve(path)?;
        if file.is_dir() {
            file = self.resolve(&BugBundle::file_in(&file).map_err(session_error)?)?;
        }
        let text = std::fs::read_to_string(&file).map_err(|e| io_error("read", &file, &e))?;
        let bundle = BugBundle::read(&text).map_err(|e| {
            let message = format!("{} is not a bug report or replay: {e}", file.display());
            error(ErrorCode::Replay, message)
        })?;
        let entry = self.registry.get(&bundle.game).map_err(|e| AgentError {
            code: ErrorCode::Replay,
            message: format!(
                "the report is for a game that is not registered: {}",
                e.message
            ),
            ..e
        })?;
        let cond = expect.map(Condition::parse).transpose();
        let cond = cond.map_err(|e| error(ErrorCode::BadInputs, e.to_string()))?;
        let tests = self.resolve(&tests.unwrap_or_else(|| PathBuf::from("tests")))?;
        for inside in ["data", "suite/main.rs"] {
            if tests.join(inside).exists() {
                self.resolve(&tests.join(inside))?;
            }
        }
        let check: Check = (entry.repro)(&bundle, cond.as_ref()).map_err(repro_error)?;
        let mut message: String = check
            .warnings
            .iter()
            .map(|w| format!("warning: {w}\n"))
            .collect();
        let answer =
            |test: Option<PathBuf>, data: Option<PathBuf>, message: String| Response::Reproduced {
                game: bundle.game.clone(),
                tick: bundle.tick,
                hash: bundle.hash.clone(),
                reproduced: check.diverged.is_none(),
                diverged_at: check.diverged.as_ref().map(|d| d.tick),
                test,
                data,
                fails_now: check.fails_now.as_ref().map(Result::is_ok),
                message,
                warnings: check.warnings.clone(),
            };
        if let Some(d) = &check.diverged {
            message += &format!(
                "the {} bug report does not reproduce on this build: the state at tick {} has hash {}, the report \
                 recorded {}; nothing was written",
                bundle.game, d.tick, d.found, d.expected
            );
            return Ok(answer(None, None, message));
        }
        let spec = TestSpec {
            bundle: &bundle,
            game_type: entry.type_path,
            api: FACADE_API,
            expect: cond.as_ref(),
        };
        let written = game::regression::write(&tests, &spec)
            .map_err(|e| io_error("write the test into", &tests, &e))?;
        message += &format!(
            "the {} bug report at tick {} reproduces bit for bit (hash {}); wrote {} and {}\n",
            bundle.game,
            bundle.tick,
            bundle.hash,
            within(&written.test, &tests),
            within(&written.data, &tests)
        );
        if let Some(warning) = package_warning(&tests) {
            message += &format!("warning: {warning}\n");
        }
        if written.harness.is_some() {
            message += "added the test to suite/main.rs\n";
        }
        message += &match &check.fails_now {
            Some(Ok(why)) => format!("the test fails now, as it should: {why}"),
            Some(Err(warning)) => format!("warning: {warning}"),
            None => "edit its expected_behavior test to say what should have happened".to_string(),
        };
        Ok(answer(Some(written.test), Some(written.data), message))
    }
}
