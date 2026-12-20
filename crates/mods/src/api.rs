//! What a game offers its mods (contract rule 18): hooks it calls, facts and tables mods may read, commands mods may
//! issue, and the limits. Declared once as data, usually in a `LazyLock`.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// A hook: a point where the game calls every mod that exports a function of this name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct HookSpec {
    pub name: String,
    /// At most 4 parameters, each an `i64`.
    pub params: Vec<String>,
    /// Whether the hook returns one `i64`.
    pub returns: bool,
    pub doc: String,
}

/// A named integer the game publishes for one call.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct FactSpec {
    pub name: String,
    pub doc: String,
}

/// A named grid of integers with named columns, such as one row per enemy.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TableSpec {
    pub name: String,
    /// At most 16 columns.
    pub columns: Vec<String>,
    pub max_rows: u32,
    pub doc: String,
}

/// A request a mod may make during a call, applied by the game after the call succeeds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CommandSpec {
    pub name: String,
    /// At most 4 parameters, each an `i64`.
    pub params: Vec<String>,
    pub doc: String,
}

/// What mods may spend (rules 21 and 22). [`ModLimits::MAX`] caps what a game may allow.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ModLimits {
    /// Fuel for one call.
    pub fuel_per_call: u64,
    /// Fuel for one mod in one tick.
    pub fuel_per_tick: u64,
    /// Fuel for all mods together in one tick.
    pub fuel_per_tick_total: u64,
    /// Linear memory pages (64 KiB each).
    pub memory_pages: u32,
    /// Bytes of data segments.
    pub data_bytes: u32,
    /// Keys in one mod's store.
    pub store_keys: u32,
    /// Commands in one call.
    pub commands_per_call: u32,
}

impl ModLimits {
    pub const DEFAULT: ModLimits = ModLimits {
        fuel_per_call: 1_000_000,
        fuel_per_tick: 2_000_000,
        fuel_per_tick_total: 8_000_000,
        memory_pages: 4,
        data_bytes: 256 * 1024,
        store_keys: 1024,
        commands_per_call: 256,
    };
    pub const MAX: ModLimits = ModLimits {
        fuel_per_call: 100_000_000,
        fuel_per_tick: 100_000_000,
        fuel_per_tick_total: 400_000_000,
        memory_pages: 64,
        data_bytes: 4 * 1024 * 1024,
        store_keys: 65_536,
        commands_per_call: 4096,
    };
}

/// A game's mod API. Mods name what they use, so adding or reordering facts, tables, columns and commands never
/// breaks a mod (rule 19); removing or changing one raises `oldest`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ModApi {
    pub version: u32,
    pub oldest: u32,
    pub hooks: Vec<HookSpec>,
    pub facts: Vec<FactSpec>,
    pub tables: Vec<TableSpec>,
    pub commands: Vec<CommandSpec>,
    pub limits: ModLimits,
}

/// Panics unless `name` matches `[a-z][a-z0-9_]{0,31}`: a bad name in fixed API data is a bug.
fn check_name(kind: &str, name: &str) {
    let ok = name.len() <= 32
        && name.bytes().next().is_some_and(|b| b.is_ascii_lowercase())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
    assert!(
        ok,
        "mod API {kind} name {name:?} must be 1 to 32 of a-z, 0-9 and _, starting with a letter"
    );
}

fn check_unique<'a>(kind: &str, name: &str, mut existing: impl Iterator<Item = &'a str>) {
    check_name(kind, name);
    assert!(
        existing.all(|n| n != name),
        "mod API {kind} {name:?} is declared twice"
    );
}

fn names(params: &[&str], kind: &str, max: usize) -> Vec<String> {
    assert!(
        params.len() <= max,
        "a mod API {kind} has at most {max} entries"
    );
    for (i, p) in params.iter().enumerate() {
        check_unique(kind, p, params[..i].iter().copied());
    }
    params.iter().map(|p| p.to_string()).collect()
}

impl ModApi {
    /// An empty API of `version`, accepting mods written for exactly that version.
    pub fn new(version: u32) -> ModApi {
        ModApi {
            version,
            oldest: version,
            hooks: Vec::new(),
            facts: Vec::new(),
            tables: Vec::new(),
            commands: Vec::new(),
            limits: ModLimits::DEFAULT,
        }
    }

    /// Also accepts mods written for versions `oldest` and later.
    pub fn oldest(mut self, oldest: u32) -> ModApi {
        assert!(
            oldest <= self.version,
            "a mod API's oldest version is at most its version"
        );
        self.oldest = oldest;
        self
    }

    pub fn hook(mut self, name: &str, params: &[&str], returns: bool, doc: &str) -> ModApi {
        check_unique("hook", name, self.hooks.iter().map(|h| h.name.as_str()));
        assert!(
            name != "memory",
            "the hook name \"memory\" is reserved for a module's memory export"
        );
        let params = names(params, "hook parameter", 4);
        self.hooks.push(HookSpec {
            name: name.into(),
            params,
            returns,
            doc: doc.into(),
        });
        self
    }

    pub fn fact(mut self, name: &str, doc: &str) -> ModApi {
        check_unique("fact", name, self.facts.iter().map(|f| f.name.as_str()));
        self.facts.push(FactSpec {
            name: name.into(),
            doc: doc.into(),
        });
        self
    }

    pub fn table(mut self, name: &str, columns: &[&str], max_rows: u32, doc: &str) -> ModApi {
        check_unique("table", name, self.tables.iter().map(|t| t.name.as_str()));
        assert!(
            !columns.contains(&"len"),
            "the column name \"len\" is reserved for a table's row count"
        );
        let columns = names(columns, "table column", 16);
        self.tables.push(TableSpec {
            name: name.into(),
            columns,
            max_rows,
            doc: doc.into(),
        });
        self
    }

    pub fn command(mut self, name: &str, params: &[&str], doc: &str) -> ModApi {
        check_unique(
            "command",
            name,
            self.commands.iter().map(|c| c.name.as_str()),
        );
        let params = names(params, "command parameter", 4);
        self.commands.push(CommandSpec {
            name: name.into(),
            params,
            doc: doc.into(),
        });
        self
    }

    /// Replaces the limits; each must lie between 1 and [`ModLimits::MAX`], and the fuel budgets must nest:
    /// `fuel_per_call <= fuel_per_tick <= fuel_per_tick_total`, so a mod that never stops always faults instead of
    /// starving the mods after it.
    pub fn limits(mut self, limits: ModLimits) -> ModApi {
        let words = |l: ModLimits| {
            let small = [
                l.memory_pages,
                l.data_bytes,
                l.store_keys,
                l.commands_per_call,
            ];
            [l.fuel_per_call, l.fuel_per_tick, l.fuel_per_tick_total]
                .into_iter()
                .chain(small.map(u64::from))
        };
        let mut pairs = words(limits).zip(words(ModLimits::MAX));
        let within = pairs.all(|(v, max)| (1..=max).contains(&v));
        assert!(within, "mod limits must lie between 1 and ModLimits::MAX");
        let nested = limits.fuel_per_call <= limits.fuel_per_tick
            && limits.fuel_per_tick <= limits.fuel_per_tick_total;
        assert!(
            nested,
            "mod fuel must nest: fuel_per_call <= fuel_per_tick <= fuel_per_tick_total"
        );
        self.limits = limits;
        self
    }

    pub fn hook_index(&self, name: &str) -> Option<usize> {
        self.hooks.iter().position(|h| h.name == name)
    }

    pub fn fact_index(&self, name: &str) -> Option<usize> {
        self.facts.iter().position(|f| f.name == name)
    }

    pub fn table_index(&self, name: &str) -> Option<usize> {
        self.tables.iter().position(|t| t.name == name)
    }

    pub fn command_index(&self, name: &str) -> Option<usize> {
        self.commands.iter().position(|c| c.name == name)
    }

    /// Everything a mod author or an agent needs (rule 30): every hook, fact, table, column and command with the
    /// exact import or export it is, the `linterna` functions, the limits, [`crate::RUNTIME`] and the state pointer
    /// where a game keeps its mods.
    pub fn schema(&self) -> Value {
        let sig = |n: usize, result: &str| {
            let params = vec!["i64"; n].join(", ");
            format!("({params}) -> {result}")
        };
        json!({
            "runtime": crate::RUNTIME,
            "api": {"version": self.version, "oldest": self.oldest},
            "state_pointer": "/mods",
            "hooks": self.hooks.iter().map(|h| json!({
                "name": h.name, "params": h.params, "doc": h.doc,
                "export": format!("{} {}", h.name, sig(h.params.len(), if h.returns { "i64" } else { "()" })),
            })).collect::<Vec<_>>(),
            "facts": self.facts.iter().map(|f| json!({
                "name": f.name, "doc": f.doc, "import": format!("fact {} () -> i64", f.name),
            })).collect::<Vec<_>>(),
            "tables": self.tables.iter().map(|t| json!({
                "name": t.name, "max_rows": t.max_rows, "doc": t.doc,
                "imports": std::iter::once(format!("table {}.len () -> i32", t.name))
                    .chain(t.columns.iter().map(|c| format!("table {}.{c} (i32) -> i64", t.name)))
                    .collect::<Vec<_>>(),
            })).collect::<Vec<_>>(),
            "commands": self.commands.iter().map(|c| json!({
                "name": c.name, "params": c.params, "doc": c.doc,
                "import": format!("command {} {}", c.name, sig(c.params.len(), "()")),
            })).collect::<Vec<_>>(),
            "linterna": [
                "linterna tick () -> i32",
                "linterna rand (i32, i32) -> i32",
                "linterna get (i32) -> i64",
                "linterna set (i32, i64) -> ()",
                "linterna emit (i32, i32) -> ()",
                "linterna log (i32, i32) -> ()",
            ],
            "limits": self.limits,
        })
    }
}
