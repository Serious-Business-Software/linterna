# Linterna design by goals contract (DG)

## Purpose and scope

Let a developer state what play should feel like as numbers, and have the engine find game parameters that make it so. The developer writes outcome targets ("the median first-level clear for a novice is 90 to 150 seconds", "under 5 percent of novice runs die to spikes", "a one-handed player clears level 1 in most runs"). Bots that play the game, each degraded by a skill profile (reaction delay, hesitation, aim error, missed presses, one hand, slow movement), play it headlessly by the thousand on every core; a tuner searches the game's config for values that meet the targets; and a report gives each goal's estimate with its uncertainty, before and after, plus death heat maps, difficulty curves and replays of the runs that explain the numbers. Every number in the report can be reproduced exactly from the report alone.

The contract covers: the goals file (runs, stops, metrics, goals, profiles, parameters, budgets); the `Bot` trait and the skill layer; seeds and the run loop; metrics and statistics with censoring and confidence intervals, all in integers; the tuner's search; where runs execute (local cores, then remote hosts such as the Hetzner gate box) and how results stay reproducible; the report, heat maps, difficulty curves and kept replays; the command line, the agent tool and the facade; performance; conformance tests.

Outside this contract: learning bots (reinforcement learning, imitation of recorded players) and bots driven by a language model; tuning anything other than config values (code, level layouts, generated content); playtest analytics from real players; cloud execution services billed per second (owner policy: no Modal); a graphical dashboard (the report is files; an on-demand viewer is a later tool).

## Current path (checked 2026-12-17 on `develop` 919245f2)

- A game is `Game::init(config, seed)` plus a pure `tick(state, inputs, ctx)` over `Game::State: Clone + Serialize` ([game](../../../crates/game/src/lib.rs)). `Game::Config` is `Serialize + DeserializeOwned + JsonSchema`, fixed at `init`; `game::overrides::apply_overrides` replaces config values by RFC 6901 pointer before validation, which is how `--set /p2="bot"` works on the command line ([overrides](../../../crates/game/src/overrides.rs)). `ConfigError` names a bad field.
- `Inputs` holds four `PlayerInput { axis: [i8; 2], buttons: u16 }` slots and `aim: [Option<[i16; 2]>; 4]`, plus `mouse`, `ui` and (RN-1) `net` ([input](../../../crates/game/src/input.rs)).
- Events: `TickCtx::emit(kind: &'static str, id, value)` and `emit_at` with a `WorldPos` ([ctx](../../../crates/game/src/ctx.rs)); `Session::events()` and `event_positions()` give the last tick's. Pong emits `paddle_hit`, `score` and `win`; Lantern emits `caught` (id the wanderer) and `escaped`, without positions. `Game::run_end` gives an end-screen summary.
- `Session<G>` ([session](../../../crates/game/src/session.rs)) steps, records inputs, hashes and events, and `record()` gives a `GameReplay` that `verify::<G>` re-runs. Replay queries (RQ-1, RQ-2, [query](../../../crates/game/src/query.rs)) evaluate a `Condition` (`<pointer> <op> <json>`, integer ordering only) on `Session::state_json()` per tick: `first_tick`, `spans`, `count`. `Condition::parse` is public; the per-state check (`matches`) and the evaluation check (`validate_for_eval`) are private ([query.rs:143,152](../../../crates/game/src/query.rs)), so another crate cannot test a condition against one state today. `Session::step` always appends the tick's inputs, hash and events to its logs ([session.rs:254](../../../crates/game/src/session.rs)), so a long run grows memory with its length even with snapshots off.
- Bots today are config switches inside games: Pong's `Controller::Bot` with `bot_reaction_ticks` and `bot_speed` ([pong](../../../crates/pong/src/lib.rs), `bot.rs`), Lantern's `bot: bool` with `bot::next_cell`. Survival's playtest bots (LOG G7: `sneaky`, `careless`, `greedy` with causes of death and a tuning table) and Garland's level-checking bot moved to their own repositories with those games (GS-10). Nothing in the engine runs bots in bulk, in parallel, or tunes anything.
- Horde tuning scenarios (LOG F-19): `sim::Scenario` files in `scenarios/` that the gate's `determinism` check runs, plus held-out scenarios kept outside the repository so nothing is tuned to them. The idea that a tuned result must be confirmed on data the tuner never saw carries over (rule 24).
- The agent (`crates/agent`) runs sessions one after another in one process; `agent::entry::<G>` and `app::Catalog::game::<G>` register games for the command line and MCP ([registry](../../../crates/app/src/registry.rs)). The engine's own games are listed in `const GAMES: &[Registered]`, built by `const fn game::<G>(..)`; `Registered` is `Copy` and holds `agent: fn(&'static str, &'static str) -> agent::GameEntry`. Two existing tests pin the agent's surface: `crates/agent/tests/ui_command_count.rs` (14 command names, 14 `Command` and 11 `Response` schema variants) and `crates/app/tests/mcp_ui_tool.rs` (14 MCP tools). A game in its own repository builds a `Catalog` in its xtask and gets the engine's command line (GUIDE "A game in its own repository").
- `rayon` is approved and used by `sim`; `png` is approved. `FLOAT_FREE_CRATES` is `fixed, sim, geom, physics, nav, world, netplay`. `fixed` has `isqrt_u64`, `Rng` and `rand(seed, tick, id, stream)`.
- Hosts for heavy work: this Mac; the iMac builder; the Hetzner gate server (20 threads, shared by every project's gates through gogate, with a machine-wide `heavy` wrapper allowing two heavy jobs at once). Owner policy: dedicated machines, never per-second cloud.

## Crate ownership

| Crate | Owns | New dependencies |
| --- | --- | --- |
| `game` | `Condition::eval` and `Condition::check` made public, `Session::unrecorded` (rule 8a; step DG-P) | none |
| `goals` (new, `--allow-new-member goals`, float-free) | The goals file types and their validation; `Bot`, `Intent`, `SkillProfile` and the skill layer; seeds; the run loop and `RunRecord`; metrics; statistics and goal status; the tuner; `Executor`, `LocalPool` and the batch protocol; the report model, `report.json`, `report.md`, heat-map grids and PNGs, difficulty curves as CSV and SVG; kept-replay selection; `goals::conformance` (library code: the `Corridor` test game, its bot, and the executor conformance suite) | none (`game`, `fixed`, `serde`, `serde_json`, `schemars`, `thiserror`, `png`, all approved and all in DG-1a's manifest; `proptest` dev-only) |
| `goals_remote` (new) | `SshExecutor` (rule 21) over `std::process` and `ssh`; the worker's stdin and stdout protocol | none |
| `agent` | `GameEntry::bots`, `entry::<G>` taking the bots, the `goals` command (rule 27) | `goals` |
| `app` | `Registered::bots`, `Catalog::bot`, the `linterna goals` subcommands `evaluate`, `tune`, `reproduce`, `query` and `worker` (rule 26), the capture overlay for heat maps (rule 18) | `goals`, `goals_remote` |
| `pong`, `lantern` | `PongBot` and `LanternBot` implementing `Bot`, and committed goals files (DG-14) | `goals` |
| `linterna` | The `goals` feature (default on), `linterna::goals`, prelude entries for `Bot` and `Intent` | none |
| `xtask` | `goals` in `FLOAT_FREE_CRATES` (DG-G); nothing else in the gate changes | none |

## Glossary

- **Run**: one play of the game from `init` to a stop, by one bot per bot slot, with one skill profile per bot, one game seed and one bot seed.
- **Stop**: what ends a run: a named event, a state condition, `Game::run_end` returning `Some`, or the tick limit.
- **Metric**: one integer (or nothing) extracted from a run: a time to something, a count, a final value, a category.
- **Goal**: a statistic of a metric over a run set for one profile, compared with a target.
- **Candidate**: one assignment of values to the file's parameters, applied to the base config.
- **Evaluation**: the run set of one candidate: runs `0..n` for each profile a goal names, giving every goal's estimate, interval and status.
- **Run index**: the integer that, with the file's seed, determines a run's game and bot seeds. Every candidate uses the same indices (common random numbers, rule 23).
- **Held-out range**: run indices from 1,000,000 up, never used while searching, used only to confirm the result (rule 24).

## Contract seam

Signatures omit visibility, derives and bodies unless they matter.

### Bots (game-facing)

```rust
/// What a bot wants to do this tick, before the skill layer degrades it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Intent {
    player: PlayerInput,          // axis -1..=1 per axis, buttons
    aim: Option<[i16; 2]>,        // as Inputs::aim
    crank: CrankIntent,           // Turn(i16), Point { angle, speed } or Dock; Turn(0) by default
}
/// A player for goal runs. Implementations follow the determinism rules of a game tick: no floats, no clocks,
/// no HashMap iteration, no threads; randomness only from `rng` (rule 5).
trait Bot<G: Game>: Send + 'static {
    /// A fresh bot for a run, given the run's config, its starting state and the player slot it plays (0..4).
    fn start(config: &G::Config, state: &G::State, slot: u8) -> Self where Self: Sized;
    /// The bot's intent for tick `tick`, seeing the state before that tick (the state a player sees).
    fn intent(&mut self, state: &G::State, tick: u32, rng: &mut Rng) -> Intent;
}
```

### The skill layer

```rust
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct SkillProfile {
    name: String,
    reaction_ms: [u32; 2],        // per-run constant delay, drawn uniformly from this inclusive range
    hesitation_ms: u32,           // extra delay before each change, drawn per change from 0..=this
    min_hold_ms: u32,             // a held input stays at least this long
    aim_error_deg: u32,           // aim and axis direction turned by up to this, triangular distribution
    press_miss_per_mille: u32,    // each new press is missed with this probability
    hands: Hands,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Hands {
    Both,
    /// Only `buttons` (a mask) and, if `axis`, the axis are reachable; with `one_at_a_time`, a tick carries either
    /// axis or buttons, never both (rule 9).
    One { buttons: u16, axis: bool, one_at_a_time: bool },   // aim is reachable only with `axis` (the stick hand)
}
impl SkillProfile {
    fn preset(name: &str) -> Option<SkillProfile>;   // "perfect", "expert", "average", "novice", "slow", "one_handed"
}
/// A `SkillProfile` converted to ticks at load (rule 1): `reaction: [u32; 2]`, `hesitation`, `min_hold` in ticks,
/// `aim_error_deg`, `press_miss_per_mille` and `hands` unchanged.
struct TickProfile { reaction: [u32; 2], hesitation: u32, min_hold: u32, aim_error_deg: u32, press_miss_per_mille: u32, hands: Hands }
/// The degraded input stream for one bot in one run. Pure; its state lives with the run.
struct Skilled {
    profile: TickProfile,         // the profile converted to ticks (rule 1)
    delay: VecDeque<Intent>,      // intents waiting out the reaction delay
    reaction: u32,                // `R`, drawn at run start (rule 6)
    accepted: Intent,             // the last candidate the layer accepted, before degradation (rule 6)
    turned: Intent,               // `accepted` after accuracy, before missed presses and hands (rule 6)
    output: Intent,               // what is played: `accepted` after accuracy, missed presses and hands
    pending: Option<u32>,         // the ready tick of a change in progress
    held_since: u32,              // the tick `accepted` was last changed
    suppressed: u16,              // buttons whose press was missed, held released until the candidate releases them
    rng: Rng,                     // stream `slot + 4` (rule 6)
}
impl Skilled {
    fn new(profile: &SkillProfile, tick_rate: u32, rng: Rng) -> Skilled;
    /// The input actually played on tick `tick`, from the bot's intent for that tick.
    fn play(&mut self, tick: u32, intent: Intent) -> Intent;
}
```

### The goals file and results

```rust
/// A goals file (`*.goals.json`, rule 1). Field by field in `docs/goals-format.md` (DG-1).
struct GoalsFile {
    version: u32,                 // 1
    game: String,                 // Game::NAME
    config: Option<Value>,        // the base config; the game's default when absent
    seed: u32,
    players: Vec<BotSlot>,        // which slots bots play; others idle
    profiles: BTreeMap<String, ProfileRef>,  // a preset name or a full SkillProfile or a preset with overrides
    run: RunSpec,
    metrics: BTreeMap<String, MetricSpec>,
    goals: Vec<GoalSpec>,
    params: Vec<ParamSpec>,       // empty for evaluate-only files
    budget: Budget,
    report: ReportSpec,           // heat maps, curves, kept replays
}
struct BotSlot { slot: u8, bot: String /* registered bot name; every slot of one file names the same bot (rule 2) */, profile: Option<String> /* default "average" */ }
struct RunSpec {
    stops: Vec<StopSpec>,         // first that happens ends the run; order breaks ties within a tick
    max_seconds: u32,             // always a stop; 1..=7200
    check_every: u32,             // ticks between condition checks (rule 8), default 6
}
enum StopSpec { Event(EventMatch), Condition(String /* RQ condition text */), RunEnd }
struct EventMatch { kind: String, id: Option<u32>, value: Option<i32> }
enum MetricSpec {
    TimeTo(StopSpec),             // ticks until it first happens; censored if never (rule 13)
    Count(EventMatch),            // matching events over the run
    Final(String),                // integer at a pointer when the run stops
    StoppedBy,                    // index of the stop that ended the run (the tick limit is the last index)
    Category { event: String, field: Field, names: BTreeMap<String, i64> },  // of the last matching event
    Progress(String),             // integer at a pointer when the run stops, for difficulty curves
}
struct GoalSpec {
    name: String,
    profile: String,
    metric: String,
    stat: Stat,                   // Percentile(1..=99), Mean (not on TimeTo), Rate(Predicate)
    target: Target,               // Between(lo, hi), AtMost(x), AtLeast(x); in the metric's unit
    unit: Unit,                   // Ticks, Seconds, PerMille, Count, Raw
    weight: u32,                  // 1 by default
}
struct ParamSpec { pointer: String, kind: ParamKind /* Int or Fx */, encoding: Option<Encoding> /* Raw or Decimal; required for Fx, refused for Int (rule 3) */, min: String, max: String, step: String }
struct Budget { runs_per_eval: u32, max_runs: u64, jobs: Option<u32> }   // max_runs counted as rule 22a says

/// What one run produced. Every field is an integer or text, so equality is exact.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct RunRecord {
    candidate: u32,
    profile: u16,
    run: u32,                     // run index
    game_seed: u32,
    bot_seeds: Vec<u32>,
    stopped_by: u16,
    ticks: u32,
    final_hash: StateHash,
    metrics: Vec<Option<i64>>,    // in the file's metric order
    positions: Vec<(u16 /* heat map */, [i64; 2] /* raw Q16.16 world units, chunks folded in */)>,
    progress: Option<i64>,
}
struct Evaluation { candidate: Candidate, records: Vec<RunRecord> /* in index order */, goals: Vec<GoalResult>,
                    loss: u64, digest: u64 }
struct GoalResult { estimate: Estimate, interval: [Bound; 2], status: Status /* Met, Missed, Uncertain */,
                    runs: u32, censored: u32, missing: u32 }
enum Estimate { At(i64), NotReached, NoData }       // NotReached: later than the tick limit (rule 13)
enum Bound { Open, At(i64), NotReached }          // Open: no bound on that side (rule 13)
```

### Running and tuning

```rust
/// A registered, type-erased game plus bot, so the command line and agent run goals without knowing `G`.
/// `Copy`, built by a `const fn`, so it fits the engine's `const GAMES` registry (rule 25).
#[derive(Clone, Copy)]
struct GoalRunner {
    game: &'static str,           // Game::NAME
    bot: &'static str,            // the bot's registered name
    about: &'static str,
    tick_rate: u32,               // the game's TICK_RATE, for unit conversion at load
    /// Rule 2's game checks: the base config through `init`, stop and metric pointers and conditions.
    check: fn(&GoalsFile) -> Result<ResolvedFile, Vec<GoalsError>>,
    /// Whether `init` accepts a candidate's config (rule 22: a refused candidate is never run).
    accepts: fn(&ResolvedFile, &Candidate) -> Result<(), String>,
    /// One run, unrecorded (rule 8); the unit every executor calls.
    run_item: fn(&ResolvedFile, &Candidate, u16 /* profile */, u32 /* run */) -> Result<RunRecord, GoalsError>,
    /// The same run with recording, saved as a `GameReplay` at the path (rule 19).
    replay: fn(&ResolvedFile, &Candidate, u16, u32, &Path) -> Result<RunRecord, GoalsError>,
    /// RQ's `first_tick` and `count` over a saved replay (rule 26's `query`).
    query: fn(&Path, &str) -> Result<(Option<u32>, u32), GoalsError>,
}
const fn runner<G: Game, B: Bot<G>>(bot: &'static str, about: &'static str) -> GoalRunner;

/// Work to do: runs of candidates, each fully determined by (file, candidate, profile, run index). An executor
/// calls `runner.run_item` once per item.
struct Batch { items: Vec<(u32 /* candidate */, u16 /* profile */, u32 /* run */)>, candidates: Vec<Candidate> }
trait Executor {
    /// Every item's record, in the batch's item order, or an error. Order and contents may not depend on how the
    /// work was split (rule 20).
    fn run(&mut self, runner: &GoalRunner, file: &ResolvedFile, batch: &Batch) -> Result<Vec<RunRecord>, GoalsError>;
}
struct LocalPool { jobs: u32 }
fn evaluate(file: &ResolvedFile, runner: &GoalRunner, exec: &mut dyn Executor, candidate: &Candidate,
            runs: Range<u32>) -> Result<Evaluation, GoalsError>;
fn tune(file: &ResolvedFile, runner: &GoalRunner, exec: &mut dyn Executor, log: &mut dyn FnMut(&TuneStep))
        -> Result<TuneResult, GoalsError>;
fn report(file: &ResolvedFile, runner: &GoalRunner, exec: &mut dyn Executor, result: &TuneResult, out: &Path)
          -> Result<Report, GoalsError>;
```

## Fixed rules

### The goals file

1. **One file says everything.** A goals file (`<name>.goals.json`, documented in `docs/goals-format.md`) names the game, base config, seed, bot slots, profiles, run spec, metrics, goals, parameters, budget and report options. Unknown fields are errors. Every number that is a game quantity is an integer or exact decimal text (parameters of kind `Fx` are plain decimal strings read with the existing `Fx::parse`, so `"1.5"`, never a JSON float); seconds convert to ticks as `seconds * TICK_RATE` exactly, and milliseconds as `ceil(ms * TICK_RATE / 1000)`.
2. **Validation before any run.** Loading resolves defaults (`ResolvedFile`, which the report stores) and refuses with `GoalsError` naming the field: an unknown game or bot, a goal naming an unknown profile or metric, a stat that does not fit its metric (a `Rate` predicate on a numeric metric is a comparison, on a category a name), a target whose bounds are out of order, a parameter whose pointer does not exist in the base config or whose range is empty or not a whole number of steps, more than 16 parameters or 4096 grid values for one parameter, `runs_per_eval` below 16 or above 1,000,000, a `max_seconds` past 7200, a `Mean` goal on a `TimeTo` metric, a tune whose `max_runs` is below rule 22a's minimum, a condition `Condition::check` refuses, a profile with `reaction_ms` above 2000, `hesitation_ms` or `min_hold_ms` above 5000 or `aim_error_deg` above 90, an evaluate `--runs` above 1,000,000, bot slots naming different bots (one `GoalRunner` is one game and one bot type), and a base config the game refuses (`ConfigError`). Profiles are numbered in the file's `profiles` key order (a `BTreeMap`, so by name), and within an evaluation items are ordered by profile, then run index. Each candidate is also checked by `init` before its runs; a candidate the game refuses is recorded as invalid and never run (rule 22).
3. **Parameters are config values only.** A candidate is a value per parameter applied with `apply_overrides` to the base config. The tuner never changes code, seeds or the bot. Integer parameters are written as JSON integers; `Fx` parameters as the game's own encoding of `Fx` in config, which the file states with `"encoding": "raw"` (raw `i32`, as `serde_fx`) or `"encoding": "decimal"` (a decimal string, as Pong's `bot_speed`). An `Fx` grid is built in scaled-decimal integers: with `d` the most decimal places among `min`, `max` and `step`, each is read exactly as an integer times `10^-d`, the grid is `min + i * step` in those integers (rule 2 checks that `max - min` is a whole multiple of `step` there), a `decimal` value is printed back exactly with `d` places, and a `raw` value is that decimal converted to the nearest raw `Fx`, ties to even.

### Bots and skill

4. **Bots are the game's.** A bot is a game-specific competent player registered by name with the game (rule 25); the engine supplies no generic bot. The bot sees the full state (it is a stand-in for a player who can see the screen; a bot that reads hidden state is the game author's choice, which the report names with the bot). Several bot slots may play at once; slots no bot plays are idle.
5. **Bots are deterministic.** A bot is a pure function of its own fields, the state, the tick and its `Rng`, under the game tick's rules (no floats, clocks, threads, `HashMap` iteration or global state). Each bot's `Rng` is `Rng::with_stream(bot_seed, slot)`. The run loop checks this on every evaluation it reports: it re-runs the lowest-index run of each profile and the record must be identical, else `GoalsError::Nondeterministic { run }` stops the evaluation (rule 21 adds a cross-host check). The re-check catches state a bot keeps across runs (a global counter, a cache); it cannot catch every hidden input, which the bot's author owns.
6. **The skill layer.** Between a bot's intent and the inputs played, the profile, converted to ticks at load (rule 1), applies as follows. The layer keeps two inputs apart: `accepted`, the last candidate it took as a change (before any degradation), against which every change is detected; and `output`, the degraded input actually played. Both start idle (`Intent::default()`), `held_since` starts at 0 and `suppressed` at 0. Per tick `t`:
   - **Reaction.** At run start a delay `R` is drawn uniformly from `reaction` (ticks). The candidate `c` at `t` is the intent the bot returned at `t - R`; before `R` it is idle. The bot is asked every tick regardless, so it sees every state.
   - **Hesitation and hold.** If `c == accepted`, any pending change is cancelled. Otherwise, if no change is pending, one becomes pending with ready tick `max(t + h, held_since + min_hold)`, `h` drawn from `0..=hesitation`. A pending change whose candidate changes again keeps its ready tick. When `t` reaches the ready tick (and `c != accepted`), the layer accepts `c`: the previous accepted input is kept as `prev`, `accepted = c`, `held_since = t`, the pending change is cleared, and a new `output` is built from `c` by the three stages below, in order. Between acceptances `output` does not change.
   - **Accuracy.** The layer keeps `turned`, the result of this stage before missed presses and hands. Only parts that changed are turned again. If `c.player.axis != prev.player.axis` and the new axis is not zero, the axis direction is turned; else `turned` keeps its previous axis (zero when the new axis is zero). If `c.aim != prev.aim` and the new aim is `Some`, the aim is turned; else `turned` keeps its previous aim (`None` when the new aim is `None`). The next two stages work on a copy of `turned`, so a part they clear is not lost for later acceptances. A turn draws an angle in whole degrees from the triangular distribution on `-e..=e` (`e = aim_error_deg`): two draws `a, b` uniform on `0..=e`, angle `a - b`. The axis `[x, y]` (each `-1..=1`) becomes the unit vector `[x, y] * k` with `k = 1` for one non-zero component and `k = Fx` of `1/sqrt(2)` (the constant `0.70710678` read by `Fx::parse`) for two; it is turned by `x' = x cos - y sin`, `y' = x sin + y cos` with `Angle::from_degrees` and `Angle::sin_cos`, in `Fx`; each component is then quantized to `-1`, `0` or `1`: `1` when it is at least one half, `-1` when it is at most minus one half, else `0`. If both quantized components are `0` (possible only for large errors), the original axis is kept. The aim is turned in `i64`: `x' = (x * cos_raw - y * sin_raw) / 65536` and likewise for `y'`, with the raw `Fx` sine and cosine and the division rounding half away from zero, then each component saturated to `-32767..=32767` and passed through `canonical_aim` (a turned full-length diagonal can exceed `i16`, so nothing passes through `Fx` arithmetic).
   - **Accuracy of the crank (BC-1).** If `c.crank != prev.crank` and the new crank is `Point`, its angle is turned by an error angle `a - b` as above, in whole degrees round the circle; `Turn` and `Dock` are played as they are. Its draws come after the aim angle and before the missed presses, and only for `Point`, so a bot that never points a crank draws as before.
   - **Missed presses.** For each button bit, lowest first, that is set in `c` and clear in `prev`, one draw decides with probability `press_miss` whether the press is missed; a missed press sets the bit in `suppressed`. Every bit clear in `c` is cleared from `suppressed`. The output's buttons are `c.player.buttons & !suppressed`. A missed button therefore stays released until the bot releases it and presses it again (the model of a press that did not register; a bot that never releases never retries, which the guide notes).
   - **Hands.** Buttons outside the reachable mask are cleared, and the axis is zeroed if it is not reachable. With `one_at_a_time`, if the output now carries both a non-zero axis and buttons, it keeps the part that changed in this acceptance (the buttons if both did; the buttons too if neither did, as when only the aim changed) and clears the other in the output only. The crank (BC-1) is reachable with `axis`, else left still. With `one_at_a_time` a crank that is turning or pointing is a third use of the hand, after the buttons and before the axis: the first use that changed is kept, or the first use if none did.
   - **Draws.** A draw is made only when its range is non-zero, in this order: `R` at run start; `h` when a change becomes pending; at acceptance the axis angle, then the aim angle, then one draw per newly pressed button. So `perfect` makes no draws. Every draw comes from the layer's own `Rng`, stream `slot + 4` of the bot seed, separate from the bot's own stream, so a profile change never changes the bot's own decisions for the same states.
7. **Presets.** `perfect` is the identity (reaction 0, no hesitation, hold, error, misses; both hands). `expert`, `average`, `novice`, `slow` and `one_handed` have fixed values documented in `docs/goals-format.md` (DG-2 records them, with their sources in published human reaction-time and motor-control ranges, in its LOG entry), and a file may start from a preset and override fields. A preset's values never change once released; a changed preset gets a new name (`novice-2`), so old reports stay reproducible.

### Runs

8. **The run loop.** A run builds the candidate's config, creates `Session::unrecorded(config, game_seed)` (8a), starts each bot with `Bot::start(config, state, slot)`, then each tick: asks each bot for its intent on the current state, passes it through its `Skilled`, builds `Inputs` with each bot's output in its slot (axis, buttons and aim), for a game with `Game::CRANK` the crank as slot 0 moved it (BC-1; still and folded out when no bot plays slot 0) and every other field default, steps, and checks the stops in file order (stops are checked after each step, from tick index 1; tick 0, the initial state, is never a stop): event stops against the tick's events; `RunEnd` against `Game::run_end`; condition stops (RQ `Condition` text, parsed and checked by `Condition::check` at load) by `Condition::eval` on `state_json()` at the ticks where `tick % check_every == 0` (an `eval` error such as `NonIntegerOrder` from a value of the wrong type ends the evaluation with `GoalsError::Condition { run, tick, error }`); the tick limit last. Here `tick` is the session's tick index after the step (the first step makes it 1). A condition stop is therefore detected up to `check_every - 1` ticks late, which the report states with the value; `check_every` defaults to 6 because `state_json` is the costliest part of a run, and a file may set 1. The first stop that matches ends the run; its index is `stopped_by`, and `ticks` is the tick index at which it matched.
   8a. **Game seams (step DG-P).** `game` gains `Condition::eval(&self, state: &Value) -> Result<bool, QueryError>` and `Condition::check(&self) -> Result<(), QueryError>`, the existing private `matches` and `validate_for_eval` made public under these names (RQ's functions keep using them); and `Session::unrecorded(config: G::Config, seed: u32) -> Result<Session<G>, SessionError>`, a session that keeps the current state, tick and hash and, in a new `last` field, the last tick's events and positions, which `events()` and `event_positions()` return for it; it appends nothing to its input, hash or event logs and keeps no snapshots, neither the tick-0 snapshot `build` stores nor the one `with_state` pushes (`with_state` still edits the state). On it `try_record`, `seek` and `seek_with` return the new `SessionError::Unrecorded`, and `record()` (which returns `GameReplay`, not a `Result`) panics with a message naming the cause. `SessionError` gains the variant, so `crates/agent/src/registry.rs`'s match on it gains an arm. Its states, hashes and per-tick events equal a normal session's for the same inputs, which DG-P's test checks.
9. **Seeds.** `game_seed = rand(file.seed, run, 0, STREAM_GAME)` and `bot_seed[slot] = rand(file.seed, run, slot, STREAM_BOT)` with `fixed::rand` and the fixed constants `STREAM_GAME = 0x474F_0001`, `STREAM_BOT = 0x474F_0002` and `STREAM_SAMPLE = 0x474F_0003` (part of the format; changing one is a new file `version`), independent of the candidate and the profile, so every candidate and every profile meets the same levels and the same luck (rule 23). A run's record holds its seeds.
10. **Metrics.** Metrics are extracted during the run, in integers: `TimeTo` is the tick index (rule 8) at which its stop first matches, by rule 8's checks, or not reached; `Count` counts matching events over all ticks; `Final` and `Progress` read an integer at a pointer from `state_json()` at the stop (a missing pointer or a non-integer is nothing, counted in the report); `StoppedBy` is the stop index; `Category` is the named number of the last matching event's `id` or `value` (a number the `names` map does not list is reported as `other:<n>`). Heat-map positions come from the matching event's position (`emit_at`) or, for an event without one, from a pointer in the state at that tick that holds a `serde_pos` `WorldPos` or an `[x, y]` integer pair in whole units, as the report spec says; both are stored as raw Q16.16 `i64` pairs (a `WorldPos` as `chunk * CHUNK_SIZE` plus local, an integer pair times 65536), so all positions of one map share one scale; events with neither are counted and not mapped.
11. **Records, not replays.** A run keeps only its `RunRecord`. Replays are made afterwards by re-running chosen runs with recording on (rule 19), which determinism makes exact; so an evaluation's memory is its records, whatever the run length.

### Statistics

12. **Integers only.** Every statistic is computed in integers (`i64` and `i128`, `isqrt_u64` for square roots), so the same records give the same report everywhere. Times are in ticks internally and shown in seconds with three decimals by integer division.
13. **Percentiles with censoring.** For a `TimeTo` metric, a run that never reached its stop is "not reached", a value above the tick limit, later than every run that did. For other metrics a run whose metric is nothing (a missing pointer) is left out of that goal and counted as `missing`. With `n` values sorted (not reached last), the `p`-th percentile is the value at rank `k = ceil(p * n / 100)` (nearest rank), which is `NotReached` when that rank falls among censored runs. Its interval uses the order statistics at ranks `l = floor(n*p/100 - 1.96*sqrt(n*p*(100-p))/100)` and `u = ceil(n*p/100 + 1.96*sqrt(n*p*(100-p))/100) + 1`, the normal approximation to the binomial ranks (approximately 95 percent coverage, stated as such in the report), computed in integers: with `r = ceil(sqrt(n*p*(100-p) * 10^4))` (from `isqrt_u64`, plus one unless exact), both bounds use `r`, so the interval only widens. If `l < 1` the lower bound is `Open` (no bound; for `TimeTo` the lowest possible value is 1, since stops are checked from tick 1); if rank `l` falls among censored runs, the lower bound is `NotReached` too. If rank `u` falls among censored runs, or `u > n` for a `TimeTo` metric with any censored run, the upper bound is `NotReached`; if `u > n` otherwise, it is `Open`. `Mean` is refused on `TimeTo` metrics at validation; for others it is `floor` of the sum over `n` (as `i128`), with interval `mean -/+ 1.96 * s / sqrt(n)`, `s` the sample standard deviation from integer sums and an `i128` integer square root, rounded outward, approximate and labeled so; with `n < 2` both bounds are `Open`. Metric values used in a `Mean` must lie within `-2^40..=2^40`, else the goal is `NoData` with a warning naming the run, which keeps sums of squares inside `i128`.
14. **Rates.** A `Rate` is matching runs per 1000 of the goal's runs, rounded half up; a run whose metric is nothing never matches but counts in `n` (a missing value is not a success). Its interval is the Wilson score interval at z = 1.96, computed in integers with all quantities scaled by 10^6 and rounded outward.
15. **Goal status.** Status compares the interval with the target, treating `NotReached` as above every finite number and `Open` as unbounded. A goal is **Met** when the whole interval lies inside the target, **Missed** when the whole interval lies outside it on one side, and **Uncertain** otherwise. A goal needs at least 16 runs of its profile to be other than Uncertain (for `Percentile` and `Mean`, 16 non-missing runs; for `Rate`, 16 runs, missing ones included as rule 14 counts them), and a goal whose runs are all missing has `NoData` and is Uncertain.
16. **Loss.** A candidate's loss is the sum over goals of `weight * miss`, where `miss` is 0 when the estimate lies inside the target and otherwise the distance from the estimate to the nearest bound, divided by the target's scale (its width for `Between`, else the bound's magnitude, at least 1 unit), in units of 1/1000 rounded down, capped at 1000 per goal; a "unit" is one of the metric's internal unit (a tick, a per-mille, a count, a raw value). A `NotReached` estimate counts as the value `tick limit + 1` in that formula, and `NoData` counts 1000. Loss uses estimates only, not intervals. When the result of a tune is chosen, or "the best candidate so far" in rule 22, ties in loss are broken by fewer Missed goals, then fewer Uncertain, then the lower candidate number (rule 23). Rule 22's choice between the two moves of one parameter uses the same order.

### Execution

17. **Local first.** `LocalPool` runs a batch on `jobs` threads (default: the machine's available parallelism minus one, at least one; `--jobs` or `budget.jobs` overrides): `std::thread::scope` workers take the next item index from an atomic counter, each runs its item from scratch, and records go into a slot per item. Nothing a worker does depends on which worker it is or on timing. A panic in a run is caught and becomes `GoalsError::RunPanicked { candidate, profile, run, message }`, which ends the evaluation (a game that panics is a bug the report must not hide). When several items fail, workers finish their current items, take no new ones, and the error names the failing item with the lowest index, so the error is the same for any `jobs`.
18. **Heat maps and curves are computed from records.** Heat maps bin positions into cells of the spec's size (in world units, an exact decimal) over the bounding box of all positions of that map, or the spec's bounds; counts per cell are written as JSON and as a PNG (one block of 4 by 4 pixels per cell, an integer colour ramp, with the count range in the report). With `"over_capture": true` the command line composites the grid over `linterna game-capture` of the base config at tick 0, mapped through the game's `view` at that tick (rule 26; the `goals` crate writes the plain PNG and never renders). Difficulty curves, for a `Progress` metric, give per profile the per-mille of runs whose progress at the stop is at least `p`, for every `p` from the lowest to the highest value seen (at most 256 points, evenly sampled with the ends kept), as CSV and as a hand-written SVG line chart; plus, per progress value, the stop reasons of runs that ended there.
19. **Kept replays.** After the final evaluation the report keeps, per profile: the run nearest the median of each `TimeTo` goal's metric (ties to the lower index), the three lowest-index runs of each category value of each `Category` metric and each stop reason, and the three lowest-index runs that ended by the tick limit; at most 64 replays per report; when there are more, they are taken in the order of the list above (per profile in profile order), and the rest are named in the report without a replay. "The final evaluation" is the chosen candidate's held-out evaluation for a tune, and the evaluation itself for `evaluate`. Each is re-run with recording (the session's normal recording and snapshot interval 60) and saved as a `GameReplay`; the re-run's final hash must equal its record's, else `GoalsError::Nondeterministic`. The report names, for each, the path, the stop tick and why it was kept, so the agent can `load` it at that tick.
20. **Reproducible anywhere.** An evaluation's records are a function of the resolved file, the candidate and the run indices only. So the records, the goals, the loss and the `digest` are the same for any `jobs`, any executor, any machine and any re-run, for the same engine and game commit. The digest is a `StateHasher` fed every record in item order, field by field in declaration order: `u32` and `u16` fields with `write_u32`; an `i64` as its low then high 32 bits; `StateHash` as its two `u32` lanes `a` then `b`; an `Option` as `0`, or `1` then the value; a `Vec` as its length (as `u32`; records are refused if longer) then its items; an array or tuple element by element. The result is the `StateHash`'s two lanes, printed as 16 hex digits `a` then `b`. The report stores, under `provenance`: the engine commit, the game's crate name and commit, whether either working tree was dirty, the `Cargo.lock` hash, the rustc version, the resolved file, the run index ranges, and the digest of every evaluation it reports. Commits and dirty flags come from `git rev-parse HEAD` and `git status --porcelain` in the engine and game checkouts, run by the command line (the `goals` crate spawns no processes); where `git` or a checkout is unavailable they are `"unknown"`, which `reproduce` treats like a dirty tree. Wall-clock times (start, duration, runs per second) live only under a `timing` section that no digest or comparison reads. `linterna goals reproduce <report.json>` re-runs the reported evaluations and compares digests, naming the first run whose record differs. A report made from a dirty tree says so on its first line and `reproduce` warns that it cannot check the code.
21. **Remote hosts later, behind the same trait.** `goals_remote::SshExecutor` splits a batch into contiguous shards by item index, weighted by each host's `jobs`, and drives each host over `ssh <host>` with lines from the hosts file. The hosts file is JSON (`hosts.json`, read with serde; the engine has no TOML parser). A host entry names an ssh destination, `jobs`, a shard timeout, a checkout directory and a command (for the engine's own games `cargo run --release --locked -p app --bin linterna --`, for a game in its own repository its xtask). Before sending work the coordinator runs `git -C <dir> rev-parse HEAD` and `git -C <dir> status --porcelain` on the host and refuses the host (falling back to local, with a warning) unless the commit equals the coordinator's and the tree is clean; a report whose provenance is `"unknown"` or dirty cannot use remote hosts. It then runs `<command> goals worker` in that directory, so cargo builds exactly that commit. The worker reads the resolved file and its shard as one JSON document on stdin and writes one line per record, `LGW1 <json>`, plus a final `LGW1 END <count>` line; lines without the prefix (build output, test harness lines) are ignored, and a shard without its `END` line or with a wrong count is a failed host. The coordinator merges shards by item index. Before accepting a shard it re-runs locally a sample of its items, chosen after the shard returns: every item whose `rand(digest_of_shard.a ^ digest_of_shard.b, item, 0, STREAM_SAMPLE) % 64 == 0`, and at least the 4 items with the lowest such values; any difference is `GoalsError::RemoteDivergence { host, item }` naming the lowest differing item. The sample guards against accidents (a wrong build, a platform difference, a nondeterministic bot that the local re-check missed), not against a hostile host; hosts are the owner's machines. On the Hetzner box the command runs as its own user under the machine's `heavy` wrapper, so gate jobs keep their two slots' priority (open decision 2).

### Tuning

22. **The search.** Each parameter's values form a grid `min, min + step, .., max` with `L` = values minus one; parameters with `L = 0` are fixed and skipped. Write `n = runs_per_eval` and `q = n / 4` (at least 4). Every comparison between two candidates uses the same run range for both; the loss of a candidate already evaluated on `0..n` is computed on `0..q` from the first `q` records of each profile (records are in index order), at no cost. The tuner is deterministic:
   (a) evaluate the base config on `0..n`;
   (b) for each parameter in file order, evaluate it at its grid's lowest and highest values with the others at base, on `0..q`; its spread is `|loss(lo) - loss(hi)|`; order parameters by spread, widest first, ties by file order;
   (c) pattern search from the best candidate so far (by loss on `0..n` among those evaluated on `0..n`, base first), with step `s` = `max(1, L / 4)` grid positions per parameter: for each parameter in that order, the moves `-s` and `+s` (a move past either end of the grid is clamped to the end; a move that does not change the point is skipped); evaluate each on `0..q`; take the better (by loss and rule 16's tie order, then `-s` first) if its loss is below the current point's on `0..q`, evaluate it on `0..n`, and move only if its loss on `0..n` is below the current point's; after a full pass with no move, set every `s` to `s / 2`; stop when every `s` is 0, every goal is Met at the current point on `0..n`, or the next evaluation would pass the budget (22a). A candidate refused by `init` has infinite loss and is never run.
   Evaluations are cached by (candidate values, range): proposing a candidate already evaluated on that range reuses its result, costs nothing and keeps its candidate number. Every evaluation, accepted or not, is listed in the report's search log with its candidate, range, loss, goal statuses and whether it came from the cache.
   22a. **The budget.** An evaluation of a candidate on a range of `m` indices costs `m * P` runs, less the runs of any prefix of that range already evaluated for the candidate (so confirming on `0..n` after screening on `0..q` costs `(n - q) * P`, and the prefix records are reused), `P` being the number of profiles the goals name. `max_runs` counts every such cost: the base, the sweep, the pattern search and the held-out confirmation (rule 24), which costs `2 * (2n * P)` and is reserved at the start. The rule 5 re-checks and rule 19's replay re-runs are not counted (at most one run per profile per evaluation and 64 per report). Validation refuses a tune whose `max_runs` is below `n * P + 4n * P` (base plus held-out). The tuner stops before an evaluation whose cost, added to what was spent and the reserve, would pass `max_runs`.
23. **Common random numbers.** Every candidate is evaluated on the same run indices, so differences between candidates are differences of the game, not of luck; a candidate number is assigned in the order candidates are first proposed, which the rules above fix.
24. **Held-out confirmation.** The result is confirmed on runs `1_000_000 .. 1_000_000 + 2n`, which the search never used, for the base and the chosen candidate. The held-out runs are fixed by the file's `seed`: tuning the same file again sees the same held-out runs, so a developer who tunes repeatedly against them should change `seed`, which the report's held-out section says. The report's headline numbers are the held-out ones; the search-range numbers appear only in the search log. A goal Met during the search and not on held-out runs is reported as such.

### Integration

25. **Registration.** `goals::runner::<G, B>(name, about)` is a `const fn` returning a `Copy` `GoalRunner`. The engine's registry gains `bots: &'static [GoalRunner]` on `Registered`, set by a `const fn` builder (`game::<Pong>(..).with_bots(&[goals::runner::<Pong, PongTracker>("pong-tracker", "..")])`), and `Registered::agent` and `agent::entry::<G>` keep their signatures (eleven existing test files call `entry`); `agent::GameEntry` gains `bots: Vec<GoalRunner>`, empty from `entry`, and `Catalog::agent_registry` fills it as `GameEntry { bots: g.bots.to_vec(), ..(g.agent)(g.config, g.about) }`. The agent's `games` result lists each bot's name and about, and omits the field for a game without bots, so existing documented answers stay valid. A game in its own repository uses the runtime builder `Catalog::game::<G>(..).bot(goals::runner::<G, B>(..))`, which leaks a new slice holding the game's runners so far plus the new one (`Box::leak`; catalogs are built once per process) so the stored form is the same `&'static [GoalRunner]`, and refuses a runner whose `game` is not the last added game's name. Pong and Lantern implement their bots behind a `goals` feature of their own crates (default off), which `app` turns on, so the `web` build does not compile `goals` or `png`. Pong registers `pong-tracker` (the logic of `pong::bot`, with its own reaction delay set to 0, so the skill layer supplies the delay) and Lantern registers `lantern-pathfinder` (the logic of `lantern::bot::next_cell`).
26. **Command line.** `linterna goals evaluate <file> [--out DIR] [--jobs N] [--runs N] [--set POINTER=JSON]...` evaluates the base config (or `--set` overrides) and writes a report; `linterna goals tune <file> [--out DIR] [--jobs N] [--remote hosts.json]` tunes and reports; `linterna goals reproduce <report.json> [--jobs N]` checks digests (rule 20); `linterna goals query <report.json> "<condition>"` runs RQ's `first_tick` and `count` over the report's kept replays and prints, per replay, the first tick and count; `linterna goals worker` is rule 21's remote end and is not meant for people. Output folders default to `.linterna/goals/<file stem>-<digest>/`, the digest being the final evaluation's, so the same command gives the same path; an existing folder is overwritten when its `report.json` differs only under `timing` and `provenance` (so a re-run after an unrelated commit works), and is an error otherwise unless `--out` is given. An inline goals document (rule 27) uses the stem `inline-<game>`. Progress lines go to stderr; the report path is the last line on stdout.
27. **Agent.** The agent gains a `goals` command (and MCP tool) with `evaluate` and `tune` actions taking either a goals file path inside the agent's root or the goals document inline (`"goals": { ... }`, the same JSON), writing under rule 26's deterministic folder inside the root, with provenance `"unknown"` unless the hosting front end passes it in (`app` passes the same `git` provenance as the command line), a `max_runs` refused above 20,000, counted as rule 22a counts it, held-out reserve included (larger budgets belong to the command line), and returning the report's goal table, its path and the kept replays' paths and ticks, which `load` opens at the moment; the response carries no timing, so the same call gives the same response from the library, the REPL and MCP (the existing `front_end_parity` test runs the example in `docs/AGENT-INTERFACE.md` this way). The agent's `games` result lists each game's bots.
28. **Facade.** `linterna` gains a default-on `goals` feature with `linterna::goals` and prelude entries for `Bot` and `Intent`, so a game in its own repository implements bots through the facade.
29. **No change for anything else.** Apart from DG-P's additions to `game` (rule 8a) and its one arm in the agent's registry, DG-G's float-free entry, DG-9b's change to the agent's `games` response (and its example in `docs/AGENT-INTERFACE.md`), DG-11's new command with its two updated count tests and documented example, and the guide, games without bots, sessions, replays, hashes and the gate's existing checks are unchanged.

### Performance

30. **Throughput.** The skill layer and the run loop add at most 5 percent to the time of stepping a session with fixed inputs, measured on Pong; `LocalPool` reaches at least 70 percent parallel efficiency up to the machine's physical cores for Pong runs of 3600 ticks. `linterna goals evaluate --bench` prints runs per second, ticks per second and efficiency; DG-14 records the figures for this Mac and the Hetzner box in the LOG. These are bench targets, not gate checks.

## Error behavior

- Loading returns `GoalsError::File { path, reason }` for unreadable JSON and `GoalsError::Invalid { field, reason }` for rule 2; it lists every problem found, not only the first.
- A candidate refused by `init` is recorded as `Invalid { reason }` in the search log and never run; a base config refused is an error before any run.
- `RunPanicked`, `Nondeterministic { run }` and `RemoteDivergence { host, item }` stop the evaluation; the command line writes the partial search log and exits with status 2.
- An SSH host that fails or times out (per-shard timeout from the hosts file, default 30 minutes) makes its shard run locally, with a warning in the report; a host that returns malformed lines is treated as failed.
- The agent command returns errors as text naming the field or the run, as the other agent commands do.

## Conformance tests

All run headless in the gate with small run counts unless marked. Test files are new files in each crate's `tests/`. Each test names the rules it checks. "Corridor" is `goals::conformance::Corridor`: a one-dimensional test game in which the player walks right holding the axis; hazards appear at seeded ticks and must be jumped (button 1) within a `window` config value of ticks of reaching them, else the run ends with `died` (value 1 for a pit, 2 for a spike, by a seeded choice); reaching distance 1000 emits `cleared`; the player's position is `/x`. `CorridorBot` jumps on the tick a hazard is in range. Its death rate falls as `window` grows, monotonically, which the tests rely on.

### Game seams (DG-P)

0. `unrecorded_session_matches_a_recorded_one` (rule 8a): over 2,000 ticks of a small game defined in the test file (it emits events with and without positions) with scripted inputs, `Session::unrecorded` gives the same state hash and the same per-tick events and positions as `Session::new` at every tick; `try_record`, `seek` and `seek_with` on it return `SessionError::Unrecorded` and `record` panics; `Condition::eval` and `Condition::check` agree with RQ's `first_tick` and `Condition::parse` errors on conditions copied into the test from RQ-1's tests (test files cannot import each other).

### The file (DG-1)

1. `goals_file_parses_and_resolves` (rules 1, 2): the format document's example resolves with defaults; seconds and milliseconds convert to ticks as specified at 60 and 50 ticks per second.
2. `goals_file_refuses_each_bad_field` (rule 2): one case per listed refusal, each naming its field, and a file with three problems lists all three.

### Skill (DG-2)

3. `perfect_profile_is_the_identity` (rules 6, 7): over 10,000 random intents the played input equals the intent.
4. `reaction_hesitation_and_hold` (rule 6): scripted intents give the exact played sequence for fixed draws; a change cancelled before its ready tick never plays; a change whose candidate changes again keeps its ready tick and plays the newer candidate; holds are respected; with a high miss rate, a bot holding the same intent for 600 ticks causes exactly one acceptance (the degraded output never counts as a change); the draws happen in rule 6's order and `perfect` makes none.
5. `aim_error_misses_and_hands` (rule 6): the turned aims stay within the bound and average near zero over 10,000 draws; the axis quantization table for each of the eight directions at turns of 0, 14, 15, 16, 29, 30, 31, 45, 60, 75 and 90 degrees matches committed values; a changed button with an unchanged axis keeps the previous turned axis, including under `one_at_a_time` (a bot holding right that taps a button moves right again after the tap); with a large aim error, a bot holding the same intent for 600 ticks causes exactly one acceptance; a full-length diagonal aim turned 45 degrees saturates without wrapping; missed presses occur within 1 percentage point of the rate, stay suppressed while held and play when released and pressed again; one-handed masks and `one_at_a_time` behave as specified.
6. `skill_draws_never_change_the_bots_own_rng` (rule 6): the bot's own draws are the same under two profiles for the same states.

### Runs and metrics (DG-3)

7. `corridor_run_matches_a_session` (rules 8, 9): a run's final hash equals a plain recorded `Session` stepped with the inputs the run played; seeds follow rule 9 and do not depend on the candidate or profile; each bot's `start` receives its slot.
8. `stops_in_order_and_condition_lag` (rule 8): an event stop, a `RunEnd` stop, a condition stop with `check_every` 1 and 10 (detected at the next multiple of 10 of the tick index), and the tick limit; ties within a tick go to the earlier stop; `ticks` and `TimeTo` use the tick index after the step.
9. `metrics_extract_as_specified` (rule 10): each metric kind on scripted Corridor runs, including censored `TimeTo`, missing pointers, `other:<n>` categories and positions from `emit_at` and from a pointer.
10. `nondeterministic_bots_are_caught` (rule 5): a bot that reads a global counter fails the evaluation with `Nondeterministic`.

### Statistics (DG-4)

11. `percentiles_and_censoring` (rule 13): hand-worked tables, including "not reached", n = 16, 100 and 10,000, and the order-statistic ranks against values computed offline and committed as data; at n = 16 the 5th percentile's lower bound is `Open`, and the 95th's upper bound (rank 18 > n) is `NotReached` with a censored run in the data and `Open` without one; an upper rank among censored runs is `NotReached`; missing values are left out and counted; the mean's interval against committed values.
12. `rates_and_wilson_intervals` (rule 14): 0, 1, n-1 and n successes and middle cases against committed values.
13. `status_and_loss` (rules 15, 16): Met, Missed and Uncertain boundaries, including `Open` and `NotReached` bounds and `NoData`; the loss for each target kind, for `NotReached` against `AtLeast` and `AtMost` targets (with an `AtMost` 7000 ticks under a 7200-tick limit giving 28); tie-breaking.

### Execution (DG-5, DG-13)

14. `records_do_not_depend_on_jobs` (rules 17, 20): an evaluation's records and digest are identical with 1, 2, 3 and 8 jobs; the digest of a hand-built record equals a committed value (the byte encoding of rule 20).
15. `a_panicking_run_is_reported` (rule 17): a Corridor variant that panics at two seeded runs gives `RunPanicked` naming the lower-index one, with 1 and with 8 jobs.
16. `executor_conformance_local` (rules 20, 21): `goals::conformance::executor` run against `LocalPool`.
17. `ssh_executor_shards_merges_and_verifies` (rule 21): with a host command that runs the worker as a local subprocess (no network), shards merge in item order with the same digest as `LocalPool`; unprefixed lines are ignored and a missing `END` line fails the host; a worker that alters one record is caught as `RemoteDivergence` when the record is sampled (the test alters every record); a host reporting another commit or a dirty tree is refused; a failing host's shard runs locally with a warning.

### Tuning (DG-6)

18. `tuner_finds_a_window_that_meets_the_goal` (rules 22, 23): on Corridor with a novice profile and the goal "death rate between 100 and 200 per mille" over a 33-value `window` grid, the tuner's result is a grid value that a brute-force evaluation of every grid value (in the test) also finds Met, within the budget.
19. `tuner_is_deterministic_and_logs_everything` (rules 22, 22a): two tunes give identical search logs; every evaluation appears in the log, cached ones marked and not charged; moves clamp at the grid's ends; screening compares on the same range; a budget that runs out stops before the evaluation that would exceed it while keeping the held-out reserve; a `max_runs` below base plus held-out is refused at validation.
20. `held_out_runs_confirm_the_result` (rule 24): held-out indices start at 1,000,000, are never used during the search (checked from the log), and headline numbers come from them.

### Report (DG-7, DG-8)

21. `report_is_complete_and_reproducible` (rules 19, 20): the report's JSON holds provenance, goals, the search log, the held-out evaluation and kept replays; each kept replay verifies with `verify::<Corridor>` and ends at its stop tick; `reproduce` on the report succeeds, and on a report with one record edited names that run; two reports of the same tune differ only under `timing`.
22. `heat_maps_and_curves` (rule 18): binned counts for scripted positions, the PNG's size and ramp, a survival curve's points for scripted progress values and its 256-point sampling, the SVG and CSV contents.

### Integration (DG-9 to DG-12, DG-15; DG-11 also updates the two agent-surface count tests)

23. `pong_and_lantern_register_bots` (rule 25): both bots are listed through `Catalog::builtin()` and the agent's `games` (the `GAMES` table is private); a 64-run evaluation of each runs; a scratch game registers a bot through `Catalog::bot`.
24. `cli_goals_commands` (rule 26): `evaluate`, `tune` with a tiny budget, `reproduce` and `query` on Corridor through `app`'s command functions, with the report path on stdout's last line.
25. `agent_goals_command` (rule 27): through `agent::Engine`, `goals evaluate` on Corridor, by path and inline, returns the same response twice and the goal table and replay paths, `load` opens one at its tick, and a `max_runs` above 20,000, or a tune whose held-out reserve takes it past 20,000, is refused.
26. `facade_reexports_goals` (rule 28): a scratch game in a test implements `linterna::goals::Bot` through the facade.

### Proof (DG-14, not in the gate)

27. Manual, recorded in the LOG: `linterna goals tune crates/pong/pong.goals.json` and `crates/lantern/lantern.goals.json` with their reports, figures and heat maps, on this Mac and with `--remote` on the Hetzner box, with `reproduce` passing on the other machine.

## Steps and landing order

The plan (`docs/superpowers/plans/2026-12-17-design-by-goals.md`) splits this into gate-sized steps (DG-P, DG-1 to DG-15 with lettered parts, DG-G) with parallel lanes. `goals` joins the float-free list as its own step right after the crate exists (PROCESS 6.1h).

## Decisions (2026-12-17, my calls)

1. **Bots are the game's; skill is the engine's.** No generic bot can play arbitrary games well, and a bad bot makes every number meaningless. Each game writes one competent bot (as Pong, Lantern and Survival already have), and the engine makes it human: reaction, hesitation, accuracy, missed presses, one hand. One bot then stands for every skill level and accessibility need, which is what the feature promises.
2. **Degrade intents, do not delay perception.** A true perception delay would hand the bot states from `R` ticks ago, which needs a ring of state clones per run. Delaying the bot's intents by `R` ticks gives the same reaction time on every change the bot makes, costs nothing, and keeps bots simple. The difference (a bot sees the present but acts late) is stated in the guide.
3. **Integers for statistics.** The report must be reproducible bit for bit on any machine, and floating point summation order and library functions differ between platforms and thread schedules. Integer statistics with exact rounding make the digest a real proof.
4. **Distribution-free intervals and a third status.** Game outcomes are skewed and censored (runs that never clear), so normal-theory intervals would mislead. Order-statistic intervals and Wilson intervals need no distribution, and "Uncertain" tells the developer to add runs rather than trust a lucky estimate.
5. **Pattern search with common random numbers and a held-out confirmation, not Bayesian optimization.** With at most 16 parameters on integer grids and noisy but monotone-ish responses, a deterministic pattern search is easy to explain, log and reproduce, and common random numbers remove most of the noise between candidates. A held-out confirmation keeps it honest, as the horde benchmarks' held-out scenarios do. A smarter search can replace it behind `tune` later; the report format would not change.
6. **Re-run to make replays.** Storing every run's replay would cost gigabytes for a large tune; determinism lets the report re-create the few that matter, and the re-run doubles as a determinism check.
7. **Local cores first, SSH hosts second, no cloud.** Local runs need nothing; SSH to a machine the owner already pays for (the Hetzner box, the iMac) adds capacity at no extra cost, and a sampled local re-check means a remote host cannot silently change a result. Per-second cloud is out (owner policy since Modal).
8. **Config parameters only.** Config is already the game's tunable surface, validated by `init`, overridable by pointer and recorded in every replay. Tuning code or levels needs a different design.
9. **A separate crate, float-free.** The statistics and search must be integer-only to stay reproducible, so `goals` joins the float-free list; `png` is approved already; threads come from `std`.
10. **Where goal runs run (owner, 2026-12-17).** On the Macs any time; on the shared Hetzner gate box only when its gate queue is empty. Gates are the box's purpose, so a goal run must never take a slot a gate wants; an idle probe checked before every batch (rather than a schedule) follows the queue as it really is, and a busy host's share simply runs locally.

## Open decisions for the owner

1. **Skill presets.** The `novice`, `average`, `expert`, `slow` and `one_handed` values (DG-2) are taken from published reaction-time and motor-control ranges. The owner may want accessibility advisers or real playtest data to set them; until then they are documented as estimates.
2. **The Hetzner box for goal runs.** It is shared by every project's gates through gogate with two heavy slots. Options: (a) run goal shards there under `heavy` (they wait behind gates); (b) give goal runs only off-hours or a lower priority; (c) keep goal runs on this Mac and the iMac until the planned second server exists. The contract supports all three; the plan's DG-13 builds the executor and tests it locally, and the first real remote run waits for this choice. **Decided by the owner (2026-12-17): the Macs any time, and the Hetzner gate box only when its gate queue is empty ("off-hours").** The hosts file expresses the second half as an idle probe (`idle_probes`, by host name): a command run on the host before each batch is dispatched, the host taking the batch only if it exits 0 (DG-R3f).
3. **Agent budget.** The agent's `goals` command refuses more than 20,000 runs per call (held-out reserve included) so an agent cannot tie up the machine for hours; the owner may want a different cap.

## Review notes

Review rounds are recorded at the end of the plan.
