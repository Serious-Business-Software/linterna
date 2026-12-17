//! Bug report bundles and the regression tests written from them (BR-5). A generated test calls [`hash_at`],
//! [`state_at`] and [`expect`] from here; [`ReproRequest`] is what `cargo xtask repro` asks a game's binary to do.

pub use game::regression::{FACADE_API, TestSpec, Written};
pub use game::repro::*;

use anyhow::{Context, bail};
use game::Game;
use game::query::Condition;
use std::fmt;
use std::path::{Path, PathBuf};

/// Set to a [`ReproRequest`] as JSON, this makes `Play::run` check the bug report, write its regression test and
/// return without opening a window. `cargo xtask repro <bundle> --package <pkg>` sets it.
pub const REPRO_ENV: &str = "LINTERNA_REPRO";

/// Turn the bug report `bundle` (a `bundle.json`, or a report folder holding one) into a regression test in the
/// `tests` folder, asserting `expect` (a replay query such as `/alive == true`) when given.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReproRequest {
    pub bundle: PathBuf,
    pub tests: PathBuf,
    #[serde(default)]
    pub expect: Option<String>,
}

/// What a [`ReproRequest`] found and wrote.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReproOutcome {
    pub game: String,
    pub tick: u32,
    pub hash: String,
    pub written: Written,
    /// With an expectation, whether it fails at the report tick now (it should: the test is meant to fail until
    /// the bug is fixed), and why.
    pub fails_now: Option<Result<String, String>>,
    /// Version differences between the report and this build; they do not stop a report that reproduces.
    pub warnings: Vec<String>,
}

impl fmt::Display for ReproOutcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for w in &self.warnings {
            writeln!(f, "warning: {w}")?;
        }
        writeln!(
            f,
            "the {} bug report at tick {} reproduces bit for bit (hash {})",
            self.game, self.tick, self.hash
        )?;
        writeln!(f, "wrote {}", self.written.test.display())?;
        writeln!(f, "wrote {}", self.written.data.display())?;
        if let Some(harness) = &self.written.harness {
            writeln!(f, "added the test to {}", harness.display())?;
        }
        match &self.fails_now {
            Some(Ok(why)) => writeln!(f, "the test fails now, as it should: {why}"),
            Some(Err(why)) => writeln!(f, "warning: {why}"),
            None => writeln!(
                f,
                "edit its expected_behavior test to say what should have happened"
            ),
        }
    }
}

/// Reads the bundle at `path`, or `path/bundle.json` when `path` is a report folder.
pub fn read_bundle(path: &Path) -> anyhow::Result<BugBundle> {
    let file = match path.is_dir() {
        true => path.join(BUNDLE_FILE),
        false => path.to_path_buf(),
    };
    let text =
        std::fs::read_to_string(&file).with_context(|| format!("reading {}", file.display()))?;
    BugBundle::from_json(&text).with_context(|| format!("reading {}", file.display()))
}

impl ReproRequest {
    /// Checks that the report reproduces bit for bit on this build of `G` and writes its test, or says at which
    /// tick it first differs and writes nothing.
    pub fn run<G: Game>(&self) -> anyhow::Result<ReproOutcome> {
        let bundle = read_bundle(&self.bundle)?;
        let expect = self.expect.as_deref().map(Condition::parse).transpose()?;
        if let Reproduction::Diverged(d) = reproduce::<G>(&bundle)? {
            bail!(
                "the {} bug report does not reproduce on this build: the state at tick {} has hash {}, the \
                 report recorded {}",
                bundle.game,
                d.tick,
                d.found,
                d.expected
            );
        }
        let mut warnings = Vec::new();
        for (what, theirs, ours) in [
            ("game", &bundle.game_version, G::VERSION),
            ("engine", &bundle.engine_version, ENGINE_VERSION),
        ] {
            if theirs != ours {
                warnings.push(format!(
                    "the report was written by {what} version {theirs:?}; this build is {ours:?}"
                ));
            }
        }
        let fails_now = match &expect {
            Some(cond) => Some(match expect_in::<G>(&bundle, cond) {
                Err(e @ ReproError::Unmet { .. }) => Ok(e.to_string()),
                Err(e) => return Err(e.into()),
                Ok(()) => Err(format!(
                    "`{}` already holds at tick {}, so the test passes now; is that the behavior the report is about?",
                    game::regression::query_text(cond),
                    bundle.tick
                )),
            }),
            None => None,
        };
        let spec = TestSpec {
            bundle: &bundle,
            game_type: std::any::type_name::<G>(),
            api: FACADE_API,
            expect: expect.as_ref(),
        };
        let written = game::regression::write(&self.tests, &spec)
            .with_context(|| format!("writing the test into {}", self.tests.display()))?;
        Ok(ReproOutcome {
            game: bundle.game.clone(),
            tick: bundle.tick,
            hash: bundle.hash.clone(),
            written,
            fails_now,
            warnings,
        })
    }
}
