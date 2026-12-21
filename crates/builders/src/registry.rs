//! The builders a game's tool offers.

use crate::Builder;
use anyhow::{Result, bail, ensure};

/// The platforms a game can be released on, in the order they were added.
#[derive(Default)]
pub struct Builders {
    list: Vec<Box<dyn Builder>>,
}

impl Builders {
    pub fn new() -> Builders {
        Builders::default()
    }

    /// Adds a platform's builder, from this repository or any other crate.
    pub fn with(mut self, builder: impl Builder + 'static) -> Builders {
        self.list.push(Box::new(builder));
        self
    }

    /// The builders called `names`, or all of them when `names` is empty, in the order they were added. Every
    /// registered name is checked, chosen or not.
    pub fn choose(&self, names: &[String]) -> Result<Vec<&dyn Builder>> {
        let mut known: Vec<&str> = Vec::new();
        for builder in &self.list {
            let name = builder.platform();
            check_name(name)?;
            ensure!(!known.contains(&name), "two builders are called {name:?}");
            known.push(name);
        }
        ensure!(!known.is_empty(), "no platform builders are registered");
        if let Some(name) = names.iter().find(|n| !known.contains(&n.as_str())) {
            bail!("no builder for {name:?}; choose from {}", known.join(", "));
        }
        let chosen = |b: &&dyn Builder| names.is_empty() || names.iter().any(|n| n == b.platform());
        Ok(self
            .list
            .iter()
            .map(|b| b.as_ref())
            .filter(chosen)
            .collect())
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
