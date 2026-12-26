//! What a game that sells something needs in its Xcode project (HS-14): the `LinternaServices` framework, which holds
//! the only Swift in a Linterna app (its Game Center half is in `apple_social`), and Xcode's `.storekit` file in the scheme so purchases can be tried without App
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

/// The lines a `project.yml` takes for the services framework, or those of a game that has no such service.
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
        framework: bool,
        dir: &Path,
        platform: &str,
        deployment: &str,
        identifier: &str,
    ) -> StoreParts {
        if !framework {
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
                "  # The half in Swift of the services the game asks for, which it loads by name. Its source is written by the generator.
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

/// Writes the store's source into the framework's folder in the project folder `dir`, or removes the one an earlier
/// run wrote when the game no longer sells.
pub fn write_source(dir: &Path, sells: bool) -> Result<()> {
    let file = dir.join(FRAMEWORK).join(format!("{FRAMEWORK}.swift"));
    if sells {
        fs::create_dir_all(dir.join(FRAMEWORK))?;
        fs::write(file, SWIFT)?;
    } else if file.is_file() {
        fs::remove_file(file)?;
    }
    Ok(())
}
