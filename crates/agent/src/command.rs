//! The command set and its responses.

use game::replay::EventRecord;
use game::{Inputs, UiDir};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;

/// The input for a `step`: one `Inputs` held for every tick, or one per tick.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
#[allow(clippy::large_enum_variant)] // one lives for the length of a call, and callers build it directly
pub enum StepInputs {
    /// Held for every tick of the step.
    Hold(Inputs),
    /// One entry per tick; its length must equal `ticks`.
    PerTick(Vec<Inputs>),
}

impl Default for StepInputs {
    fn default() -> Self {
        StepInputs::Hold(Inputs::default())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "command", rename_all = "snake_case")]
pub enum Command {
    /// List the registered games.
    Games,
    /// A game's config JSON schema and its default config.
    Schema { game: String },
    /// Open a session on a game with a seed, a config and `--set` overrides.
    Open {
        game: String,
        seed: u32,
        config: Option<Value>,
        #[serde(default)]
        sets: Vec<String>,
    },
    /// Run a session forward some ticks, with inputs held or given per tick, and optional `max_events` cap.
    Step {
        session: String,
        ticks: u32,
        #[serde(default)]
        inputs: StepInputs,
    },
    /// Move a session to a tick, replaying its recorded inputs.
    Seek { session: String, tick: u32 },
    /// A session's state as JSON, or the part a JSON pointer names.
    State {
        session: String,
        pointer: Option<String>,
    },
    /// Render a session's frame to a PNG and describe what was drawn.
    Capture {
        session: String,
        dir: Option<PathBuf>,
        size: [u32; 2],
    },
    /// Inspect 3D pixels (hit draw id, world position, depth, normal) and target visibility/occlusion.
    #[serde(rename = "inspect_3d")]
    Inspect3d {
        session: String,
        size: Option<[u32; 2]>,
        camera_3d: Option<crate::spatial3d::CaptureCamera3d>,
        #[serde(default)]
        pixels: Vec<[u32; 2]>,
        #[serde(default)]
        targets: Vec<u32>,
    },
    /// Verify 3D grounding, intersections, framing, and landmark reachability checks.
    SpatialCheck {
        session: String,
        #[serde(default)]
        checks: Vec<crate::spatial3d::SpatialRule3d>,
    },
    /// A session's tick and state hash.
    Hash { session: String },
    /// Copy a session into a new, independent one.
    Fork { session: String },
    /// Write a session's replay to a file, optionally as compact single-line JSON with `compact: true`.
    Save { session: String, path: PathBuf },
    /// Verify a replay up to a tick or its end and open the session.
    Load { path: PathBuf, tick: Option<u32> },
    /// Re-run a replay file and report the first tick that differs.
    Verify { path: PathBuf },
    /// Rewind, change, branch: re-run a replay (a file by `path`, or an open `session`'s recording) beside a copy
    /// with its config changed by `sets` (from tick 0) and/or its inputs replaced from tick `at` for `ticks` ticks,
    /// to `until`, and report the first tick the two runs differ and diffs of their states at the divergence and at
    /// `diff_at`. `watch` and `ignore` (JSON pointers) or `ignore_initial` judge the runs by chosen state instead of
    /// the whole state's hash, which a config change needs to be judged by its effects. `keep` keeps the branch as a
    /// new session.
    Branch {
        path: Option<PathBuf>,
        session: Option<String>,
        #[serde(default)]
        sets: Vec<String>,
        #[serde(default)]
        at: u32,
        inputs: Option<StepInputs>,
        ticks: Option<u32>,
        until: Option<u32>,
        #[serde(default)]
        diff_at: Vec<u32>,
        #[serde(default)]
        watch: Vec<String>,
        #[serde(default)]
        ignore: Vec<String>,
        #[serde(default)]
        ignore_initial: bool,
        #[serde(default)]
        keep: bool,
    },
    /// Turn a bug report (an F9 report folder or its bundle.json) into a regression test: check it reproduces bit
    /// for bit, then write `bug_<game>_t<tick>.rs` and its bundle into `tests` (default `tests`). With `expect`, a
    /// replay query such as "/alive == true", the test asserts it at the report tick and fails until the bug is
    /// fixed; without, it pins the report's hash and asks for the expected behavior.
    Repro {
        path: PathBuf,
        tests: Option<PathBuf>,
        expect: Option<String>,
    },
    /// Design by goals: `evaluate` a goals file's base config with its bots, or `tune` its parameters toward its
    /// goals, writing the report under `.linterna/goals/` in the root. Give the file by `path` or the document inline
    /// as `goals`. At most 20,000 runs (held-out reserve included); larger budgets belong to `linterna goals`.
    Goals {
        action: GoalsAction,
        path: Option<PathBuf>,
        goals: Option<Value>,
    },
    /// Ask questions of a recorded replay: re-run it from tick 0, checking every tick's hash and events against the
    /// recording, and answer each question with its matches (ticks and values) and a one-line summary. `from` and
    /// `to` bound the state ticks observed (the whole replay by default). See the replay-queries contract.
    Query {
        path: PathBuf,
        #[schemars(with = "Vec<crate::query::Question>")]
        questions: Vec<Value>,
        from: Option<u32>,
        to: Option<u32>,
    },
    /// Close a session.
    Close { session: String },
    /// List a session's widgets: one line each with its role, id, rectangle, text, value and flags, laid out for
    /// the default host or the `env` given, and the warnings laying them out gave.
    Ui {
        session: String,
        env: Option<UiEnvArgs>,
    },
    /// Let the user tune a game's values by hand: opens a small panel of sliders, numbers, toggles and choices in
    /// their running game, live as they drag, and their Done writes the game's config file. Use it when the user wants
    /// to adjust or try values themselves. `open` a new `tool` as `name`, or a saved one by `name` alone. Then ask for
    /// the `result` once the user says they are done: its status and the values they changed. `list` the saved tools
    /// (of one `game`), `close` or `delete` one, and read or change the panel's look with `prefs`.
    Tool {
        action: ToolAction,
        #[serde(flatten)]
        args: ToolArgs,
    },
    /// A `step` whose inputs used `{"navigate": dir}` or that caps returned events with `max_events`: made by
    /// `parse_command`, never read or written as JSON. `navigate` has one entry for held inputs or one per tick.
    #[serde(skip)]
    StepNavigate {
        session: String,
        ticks: u32,
        inputs: StepInputs,
        navigate: Vec<Option<UiDir>>,
        max_events: Option<u32>,
    },
    /// A `save` with `compact: true`: made by `parse_command`, never read or written as JSON.
    #[serde(skip)]
    SaveCompact { session: String, path: PathBuf },
    /// A `capture` with 3D `camera_3d` or `pass` overrides: made by `parse_command`, never read or written as JSON.
    #[serde(skip)]
    Capture3d {
        session: String,
        dir: Option<PathBuf>,
        size: [u32; 2],
        camera_3d: Option<crate::spatial3d::CaptureCamera3d>,
        pass: Option<crate::spatial3d::CapturePassArg>,
    },
}

/// What a `tool` command does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ToolAction {
    Open,
    List,
    Result,
    Close,
    Delete,
    Prefs,
}

/// The fields of a `tool` command. Each action takes some of them: [`ToolAction::fields`].
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ToolArgs {
    /// The tool's name: 1 to 48 of a-z, 0-9 and -, starting with a letter. For all actions but `list` and `prefs`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// For `open`: a new tool, or a new version of the one saved as `name`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<tools::Tool>")]
    pub tool: Option<Value>,
    /// For `list`: only this game's tools.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game: Option<String>,
    /// For `open`, `result` and `close`: which window, when several are open.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window: Option<String>,
    /// For `prefs`: the fields to change of `side` (left, right), `width` (240 to 640), `text_scale` (100, 125, 150,
    /// 200), `theme` (a theme file under `dir`), `number_style` (slider, stepper) and `pause_on_open`. Null resets a
    /// field. Without `prefs` it only reads them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefs: Option<Value>,
    /// The folder the game gives to `Play::tools`, inside the root, which is the default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dir: Option<PathBuf>,
}

impl ToolAction {
    /// The fields this action takes, beside `action`.
    pub fn fields(self) -> &'static [&'static str] {
        match self {
            ToolAction::Open => &["name", "tool", "window", "dir"],
            ToolAction::Result | ToolAction::Close => &["name", "window", "dir"],
            ToolAction::List => &["game", "dir"],
            ToolAction::Delete => &["name", "dir"],
            ToolAction::Prefs => &["prefs", "dir"],
        }
    }
}

/// What a `tool` command answers. Fields that say nothing are left out.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ToolAnswer {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<tools::Status>,
    /// The values the user changed, at most one entry for each: as it was when the tool opened, and now.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edits: Vec<tools::Edit>,
    /// Whether the game's config file has the edits.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub applied: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub deleted: bool,
    /// The saved tools, for `list`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tools: Option<Vec<tools::Listed>>,
    /// All the preferences as they are now, for `prefs`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<tools::Prefs>")]
    pub prefs: Option<Value>,
}

/// The host the `ui` command lays the widgets out for; every field is optional.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UiEnvArgs {
    /// Text size in percent: 100 (the default), 125, 150 or 200.
    pub text_scale: Option<u16>,
    /// Normal (the default) or high contrast.
    pub contrast: Option<UiContrast>,
    /// A locale tag such as "en" (the default) or "pt-BR".
    pub locale: Option<String>,
    /// Safe-area insets in virtual pixels: [top, right, bottom, left] (all 0 by default).
    pub safe_area: Option<[u16; 4]>,
    /// The kind of input used last, which picks the prompts shown (keyboard_mouse by default).
    pub last_input: Option<UiInputKind>,
}

/// The theme's colour set the `ui` command lays out for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum UiContrast {
    Normal,
    High,
}

/// The kind of input the player used last.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum UiInputKind {
    KeyboardMouse,
    Touch,
    Controller,
}

/// A UI action dropped before its tick: the tick it was given for and why (`unknown`, `disabled`, `out_of_scope`,
/// `wrong_role`, `bad_value`, `same_slot`, `empty`, `not_accepted`, or `no_tree` when nothing is declared).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct UiRejected {
    pub tick: u32,
    pub reason: String,
}

/// One registered game, as `games` lists it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct GameInfo {
    pub name: String,
    pub tick_rate: u32,
    pub description: String,
    /// The game's goal bots; absent for a game without any.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bots: Vec<BotInfo>,
}

/// A goal bot a game registers (design by goals).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct BotInfo {
    pub name: String,
    pub about: String,
}

/// What a `goals` command does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum GoalsAction {
    Evaluate,
    Tune,
}

/// A replay a goals report kept: `load` it at `tick` to open the moment it shows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct KeptReplay {
    pub path: PathBuf,
    pub tick: u32,
    pub profile: String,
    pub run: u32,
    pub reasons: Vec<String>,
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "response", rename_all = "snake_case")]
pub enum Response {
    Games {
        games: Vec<GameInfo>,
    },
    Schema {
        schema: Value,
        default_config: Value,
    },
    Opened {
        session: String,
        tick: u32,
        hash: String,
    },
    Stepped {
        tick: u32,
        hash: String,
        events: Vec<EventRecord>,
        /// The UI actions dropped during the step; omitted when there were none.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        ui_rejected: Vec<UiRejected>,
        /// The number of events emitted during the step that were omitted because `max_events` was reached;
        /// omitted when zero.
        #[serde(default, skip_serializing_if = "is_zero")]
        events_omitted: u64,
    },
    /// The answer to `seek` and `hash`.
    Tick {
        tick: u32,
        hash: String,
    },
    State {
        tick: u32,
        value: Value,
    },
    Captured {
        path: PathBuf,
        size: [u32; 2],
        description: String,
    },
    Saved {
        path: PathBuf,
        ticks: u32,
    },
    Verified {
        ok: bool,
        tick: Option<u32>,
        what: Option<String>,
    },
    /// The answer to `branch`: where the runs part and how their states differ, and the kept branch's id.
    Branched {
        #[serde(flatten)]
        report: crate::branch::BranchReport,
        session: Option<String>,
    },
    /// The answer to `repro`. When a state's hash differs from the report's, `reproduced` is false, `diverged_at`
    /// names that tick and nothing is written. `fails_now` says whether the expectation fails at the report tick
    /// now (it should). `message` says all of it in words.
    Reproduced {
        game: String,
        tick: u32,
        hash: String,
        reproduced: bool,
        diverged_at: Option<u32>,
        test: Option<PathBuf>,
        data: Option<PathBuf>,
        fails_now: Option<bool>,
        message: String,
        warnings: Vec<String>,
    },
    Closed,
    /// The answer to `ui`: the widget lines and the layout's warnings.
    Ui {
        tick: u32,
        widgets: String,
        warnings: Vec<String>,
    },
    /// The answer to `goals`: the report's path, its goal table, why a tune stopped, the kept replays and the
    /// report's warnings. It carries no timing, so the same call gives the same answer.
    Goals {
        report: PathBuf,
        goals: Value,
        stop: Option<String>,
        kept: Vec<KeptReplay>,
        warnings: Vec<String>,
    },
    /// The answer to `query`: the replay's game, length and tick rate, the range observed, one result per question
    /// in order, and the summary, one line per question.
    Queried {
        game: String,
        ticks: u32,
        tick_rate: u32,
        from: u32,
        to: u32,
        results: Vec<crate::query::QueryResult>,
        summary: String,
    },
    /// The answer to `inspect_3d`: pixel picks and target visibility/blocker reports.
    #[serde(rename = "inspected_3d")]
    Inspected3d {
        tick: u32,
        has_3d: bool,
        size: [u32; 2],
        picks: Vec<crate::spatial3d::PixelPick3d>,
        visibility: Vec<crate::spatial3d::TargetVisibility3d>,
    },
    /// The answer to `tool`: small, and never the config, the state or the tool itself.
    Tool {
        #[serde(flatten)]
        answer: ToolAnswer,
    },
    /// The answer to `spatial_check`: whether all checks passed and any findings.
    SpatialChecked {
        tick: u32,
        has_3d: bool,
        ok: bool,
        findings: Vec<crate::spatial3d::SpatialFinding3d>,
    },
}
