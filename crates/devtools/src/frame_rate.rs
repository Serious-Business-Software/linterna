//! The Info.plist key that lets an iPhone app draw more than 60 frames a second. Both ways of making an iOS app write
//! it for a package that asks: the Xcode project and `cargo xtask ios`'s own bundle.

use crate::ios::package_entry;
use anyhow::{Context, Result, bail};

const KEY: &str = "CADisableMinimumFrameDurationOnPhone";
const END: &str = "</dict>\n</plist>\n";

/// Whether `package` has `frame-rate = "fastest"` under `[package.metadata.linterna]`. A game that asks for
/// `FrameRate::Fastest` needs it on an iPhone; `"standard"`, the default, is 60.
pub fn wants_fastest(metadata: &serde_json::Value, package: &str) -> Result<bool> {
    match &package_entry(metadata, package)?["metadata"]["linterna"]["frame-rate"] {
        serde_json::Value::Null => Ok(false),
        serde_json::Value::String(s) if s == "standard" => Ok(false),
        serde_json::Value::String(s) if s == "fastest" => Ok(true),
        other => bail!(
            "{package}: package.metadata.linterna.frame-rate must be \"standard\" or \"fastest\", not {other}"
        ),
    }
}

/// The app's Info.plist `xml` with the key.
pub fn allow_fastest(xml: &str) -> Result<String> {
    let body = xml.strip_suffix(END).context("not an Info.plist")?;
    Ok(format!("{body}    <key>{KEY}</key>\n    <true/>\n{END}"))
}

/// The key as a line of the Xcode project's `info: properties:`.
pub(crate) fn project_line() -> String {
    format!("        {KEY}: true\n")
}
