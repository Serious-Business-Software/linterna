//! Resolving widget text through the game's string tables (Fixed rule 14), outside the simulation.

use crate::{UiEnv, UiWarning};
use game::widget::{Arg, TextRef};
use locale::{Args, Catalog, Locale};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

/// Resolves `TextRef`s for one locale. Never fails: a missing key shows `[missing: key]` and a message that
/// cannot be formatted shows `[error: key]`, each reported once.
pub struct Strings<'a> {
    catalog: Option<&'a Catalog>,
    locale: &'a Locale,
    services: Option<&'a BTreeMap<(&'static str, u32), String>>,
    missing: RefCell<BTreeSet<String>>,
    errors: RefCell<BTreeSet<String>>,
}

impl<'a> Strings<'a> {
    pub fn new(catalog: Option<&'a Catalog>, locale: &'a Locale) -> Strings<'a> {
        Strings {
            catalog,
            locale,
            services: None,
            missing: RefCell::default(),
            errors: RefCell::default(),
        }
    }

    /// The strings of `env`: its locale and what its services say.
    pub fn of(catalog: Option<&'a Catalog>, env: &'a UiEnv) -> Strings<'a> {
        Strings {
            services: env.service_text.as_ref(),
            ..Strings::new(catalog, &env.locale)
        }
    }

    pub fn locale(&self) -> &Locale {
        self.locale
    }

    /// The text `r` shows: raw text as written, a key formatted with its arguments along the locale's
    /// fallback chain. A key argument is itself looked up.
    pub fn text(&self, r: &TextRef) -> String {
        match r {
            TextRef::Raw(s) => s.clone(),
            TextRef::Service {
                key,
                id,
                test,
                meanwhile,
            } => match self.services {
                Some(known) => known.get(&(*key, *id)).unwrap_or(meanwhile).clone(),
                None => test.clone(),
            },
            TextRef::Key { key, args } => {
                let mut formatted = Args::new();
                for (name, arg) in args {
                    match arg {
                        Arg::Int(i) => formatted.insert(*name, *i),
                        Arg::Text(s) => formatted.insert(*name, s.as_str()),
                        Arg::Key(k) => formatted.insert(*name, self.key(k, &Args::new())),
                    }
                }
                self.key(key, &formatted)
            }
        }
    }

    pub(crate) fn key(&self, key: &str, args: &Args) -> String {
        match self.catalog.and_then(|c| c.lookup(self.locale, key, args)) {
            Some(Ok(text)) => text,
            Some(Err(_)) => {
                self.errors.borrow_mut().insert(key.to_string());
                format!("[error: {key}]")
            }
            None => {
                self.missing.borrow_mut().insert(key.to_string());
                format!("[missing: {key}]")
            }
        }
    }

    /// Looks up `key` without recording missing keys (used for optional engine fallback strings).
    /// Format errors are still recorded in [`Strings::errors`].
    pub fn optional(&self, key: &str, args: &Args) -> Option<String> {
        match self.catalog.and_then(|c| c.lookup(self.locale, key, args)) {
            Some(Ok(text)) => Some(text),
            Some(Err(_)) => {
                self.errors.borrow_mut().insert(key.to_string());
                None
            }
            None => None,
        }
    }

    /// Looks up `key` with `value` and `id` event arguments without recording a missing key.
    pub fn optional_event(&self, key: &str, event: &game::Event) -> Option<String> {
        let mut args = Args::new();
        args.insert("value", i64::from(event.value));
        args.insert("id", i64::from(event.id));
        self.optional(key, &args)
    }

    /// Keys asked for and found in no table, in ascending order.
    pub fn missing(&self) -> Vec<String> {
        self.missing.borrow().iter().cloned().collect()
    }

    /// Keys whose message could not be formatted, in ascending order.
    pub fn errors(&self) -> Vec<String> {
        self.errors.borrow().iter().cloned().collect()
    }

    /// One `MissingKey` per missing key, then `RtlUnsupported` when the locale reads right to left (layout
    /// stays left to right).
    pub fn warnings(&self) -> Vec<UiWarning> {
        let mut out: Vec<UiWarning> = self
            .missing()
            .into_iter()
            .map(UiWarning::MissingKey)
            .collect();
        if self.locale.is_rtl() {
            out.push(UiWarning::RtlUnsupported(self.locale.clone()));
        }
        out
    }
}
