//! A catalog of string tables with fallback resolution and missing-key reports.

use crate::{Args, FormatError, Locale, Message, StringTable, TableError};
use std::collections::{BTreeMap, BTreeSet};

/// The loaded string tables for a default locale and its fallbacks.
///
/// ```
/// use locale::{Args, Catalog, Locale};
///
/// let mut catalog = Catalog::new(Locale::parse("en").unwrap());
/// catalog
///     .load(
///         Locale::parse("en").unwrap(),
///         "en.json",
///         r#"{"hello": "Hello {name}"}"#,
///     )
///     .unwrap();
/// let args = Args::new().with("name", "Ada");
/// let text = catalog
///     .format(&Locale::parse("en-GB").unwrap(), "hello", &args)
///     .unwrap();
/// assert_eq!(text, "Hello Ada");
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Catalog {
    default: Locale,
    tables: BTreeMap<Locale, StringTable>,
    missing: BTreeMap<Locale, BTreeSet<String>>,
}

/// An alias for [`Catalog`] for callers that prefer the longer name.
pub type LocaleCatalog = Catalog;

impl Catalog {
    /// An empty catalog whose final fallback is `default`.
    pub fn new(default: Locale) -> Catalog {
        Catalog {
            default,
            tables: BTreeMap::new(),
            missing: BTreeMap::new(),
        }
    }

    /// The locale used when none of the requested locale's parents has a key.
    pub fn default_locale(&self) -> &Locale {
        &self.default
    }

    /// Loads one JSON file for `locale`, merging it into that locale's table when it exists.
    ///
    /// The table is left unchanged when loading or merging fails, so a duplicate key or bad
    /// placeholder never leaves a partially loaded locale behind.
    pub fn load(&mut self, locale: Locale, file: &str, json: &str) -> Result<(), TableError> {
        if let Some(table) = self.tables.get_mut(&locale) {
            table.merge_json(file, json)
        } else {
            let table = StringTable::from_json(locale.clone(), file, json)?;
            self.tables.insert(locale, table);
            Ok(())
        }
    }

    /// One locale's loaded table, without fallback.
    pub fn table(&self, locale: &Locale) -> Option<&StringTable> {
        self.tables.get(locale)
    }

    /// Every loaded locale in ascending tag order.
    pub fn locales(&self) -> impl Iterator<Item = &Locale> {
        self.tables.keys()
    }

    /// Formats `key` for `locale`, following its fallback chain.
    ///
    /// A key missing from every table returns a visible `[missing: key]` marker and records the key
    /// under the requested locale. Rendering errors such as a missing argument are returned.
    pub fn format(
        &mut self,
        locale: &Locale,
        key: &str,
        args: &Args,
    ) -> Result<String, FormatError> {
        if let Some((table_locale, message)) = self.find(locale, key) {
            return message.format(table_locale, args);
        }
        self.missing
            .entry(locale.clone())
            .or_default()
            .insert(key.to_owned());
        Ok(format!("[missing: {key}]"))
    }

    /// Formats `key` for `locale` along its fallback chain like [`Catalog::format`], without recording
    /// anything: `None` when no table has the key.
    pub fn lookup(
        &self,
        locale: &Locale,
        key: &str,
        args: &Args,
    ) -> Option<Result<String, FormatError>> {
        let (table_locale, message) = self.find(locale, key)?;
        Some(message.format(table_locale, args))
    }

    /// The missing keys recorded under each requested locale, in ascending order.
    pub fn missing_keys(&self) -> &BTreeMap<Locale, BTreeSet<String>> {
        &self.missing
    }

    /// The missing keys recorded for one requested locale.
    pub fn missing_for(&self, locale: &Locale) -> Option<&BTreeSet<String>> {
        self.missing.get(locale)
    }

    /// Forgets every recorded missing key.
    pub fn clear_missing(&mut self) {
        self.missing.clear();
    }

    fn find(&self, locale: &Locale, key: &str) -> Option<(&Locale, &Message)> {
        for candidate in locale.fallback_chain(&self.default) {
            if let Some(table) = self.tables.get(&candidate)
                && let Some(message) = table.get(key)
            {
                return Some((table.locale(), message));
            }
        }
        None
    }
}
