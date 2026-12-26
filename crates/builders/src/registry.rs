//! The builders a game's tool offers.

use crate::Builder;
use anyhow::{Result, bail, ensure};

struct Entry {
    builder: Box<dyn Builder>,
    /// Only for a release that names it.
    by_name: bool,
}

/// The platforms a game can be released on, in the order they were added.
#[derive(Default)]
pub struct Builders {
    list: Vec<Entry>,
}

impl Builders {
    pub fn new() -> Builders {
        Builders::default()
    }

    /// Adds a platform's builder, from this repository or any other crate.
    pub fn with(mut self, builder: impl Builder + 'static) -> Builders {
        self.list.push(Entry {
            builder: Box::new(builder),
            by_name: false,
        });
        self
    }

    /// As [`with`](Builders::with), for a platform that only some games can run on: a release builds it when
    /// `--platform` names it, and leaves it out otherwise.
    pub fn with_by_name(self, builder: impl Builder + 'static) -> Builders {
        let mut all = self.with(builder);
        if let Some(entry) = all.list.last_mut() {
            entry.by_name = true;
        }
        all
    }

    /// The builders called `names`, or all but those [by name](Builders::with_by_name) when `names` is empty, in the
    /// order they were added. Every registered name is checked, chosen or not.
    pub fn choose(&self, names: &[String]) -> Result<Vec<&dyn Builder>> {
        let mut known: Vec<&str> = Vec::new();
        for entry in &self.list {
            let name = entry.builder.platform();
            check_name(name)?;
            ensure!(!known.contains(&name), "two builders are called {name:?}");
            known.push(name);
        }
        ensure!(!known.is_empty(), "no platform builders are registered");
        if let Some(name) = names.iter().find(|n| !known.contains(&n.as_str())) {
            bail!("no builder for {name:?}; choose from {}", known.join(", "));
        }
        let chosen = |entry: &&Entry| match names {
            [] => !entry.by_name,
            _ => names.iter().any(|name| name == entry.builder.platform()),
        };
        let chosen = self.list.iter().filter(chosen);
        let chosen: Vec<&dyn Builder> = chosen.map(|entry| entry.builder.as_ref()).collect();
        ensure!(
            !chosen.is_empty(),
            "name a platform with --platform; there are {}",
            known.join(", ")
        );
        Ok(chosen)
    }
}

/// A platform's name is also a folder name, so it is kept to a safe set of characters.
pub(crate) fn check_name(name: &str) -> Result<()> {
    let first = name.chars().next().is_some_and(|c| c.is_ascii_lowercase());
    let rest = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    ensure!(
        first && name.chars().all(rest),
        "{name:?} is not a platform name: use a lowercase letter, then lowercase letters, digits or -"
    );
    Ok(())
}
