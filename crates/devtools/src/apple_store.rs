//! What a game that sells something needs in its Xcode project (HS-14): the `LinternaServices` framework, which holds
//! the only Swift in a Linterna app, and Xcode's `.storekit` file in the scheme so purchases can be tried without App
//! Store Connect. A game says it sells with `services = ["store"]` under `[package.metadata.linterna]`.

use anyhow::Result;
use serde_json::Value;
use std::fs;
use std::path::Path;

/// The framework target, and the folder of its one source file.
pub const FRAMEWORK: &str = "LinternaServices";
/// The file `cargo xtask store` writes from the game's products, beside `project.yml`.
pub const STOREKIT_FILE: &str = "Products.storekit";
const SWIFT: &str = include_str!("LinternaServices.swift");

/// Whether the value of a game's `services` key names the store.
pub fn sells(services: Option<&Value>) -> bool {
    services
        .and_then(Value::as_array)
        .is_some_and(|names| names.iter().any(|name| name == "store"))
}

/// The lines a `project.yml` takes for the store. Without one, they are those of a game that sells nothing.
pub struct StoreParts {
    /// Goes in the app target, before its `info`.
    pub dependencies: String,
    /// The app target's `scheme`.
    pub scheme: String,
    /// The framework target, after the app's.
    pub target: String,
}

impl StoreParts {
    /// For the project in `dir`, on `platform` (`iOS` or `macOS`) from `deployment` up, of the app `identifier`.
    pub fn new(
        sells: bool,
        dir: &Path,
        platform: &str,
        deployment: &str,
        identifier: &str,
    ) -> StoreParts {
        if !sells {
            return StoreParts {
                dependencies: String::new(),
                scheme: "    scheme: {}\n".into(),
                target: String::new(),
            };
        }
        let scheme = if dir.join(STOREKIT_FILE).is_file() {
            format!("    scheme:\n      storeKitConfiguration: {STOREKIT_FILE}\n")
        } else {
            "    scheme: {}\n".into()
        };
        StoreParts {
            dependencies: format!(
                "    dependencies:\n      - target: {FRAMEWORK}\n        embed: true\n        link: false\n"
            ),
            scheme,
            // The versions are the app's, which the App Store checks on an embedded framework too.
            target: format!(
                "  # The store's half in Swift, which the game loads by name. Its source is written by the generator.
  {FRAMEWORK}:
    type: framework
    platform: {platform}
    deploymentTarget: \"{deployment}\"
    sources: [{FRAMEWORK}]
    settings:
      base:
        PRODUCT_BUNDLE_IDENTIFIER: {identifier}.services
        GENERATE_INFOPLIST_FILE: YES
        SWIFT_VERSION: \"6.0\"
        MARKETING_VERSION: \"{{VERSION}}\"
        CURRENT_PROJECT_VERSION: \"{{BUILD}}\"
"
            ),
        }
    }
}

/// Writes the framework's source into the project folder `dir`.
pub fn write_source(dir: &Path) -> Result<()> {
    let folder = dir.join(FRAMEWORK);
    fs::create_dir_all(&folder)?;
    fs::write(folder.join(format!("{FRAMEWORK}.swift")), SWIFT)?;
    Ok(())
}
