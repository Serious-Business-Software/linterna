//! `cargo xtask store <game>` (HS-15): writes `Products.storekit`, the file Xcode tests purchases with, into the
//! game's Xcode project folders, and prints what is left to enter in App Store Connect and Play Console. It creates nothing in any
//! account. The products come from the game's own binary (`linterna::STORE_PRODUCTS_ENV`).

use crate::android::application_id_from_metadata;
use crate::apple_store::{self, STOREKIT_FILE};
use crate::ios::{cargo_metadata, display_name, ios_bundle_identifier, package_entry};
use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;
use serde_json::{Value, json};
use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The variable `linterna::Play::run` reads (`linterna::STORE_PRODUCTS_ENV`).
pub const ENV: &str = "LINTERNA_STORE_PRODUCTS";

/// One product, as the game lists it (`linterna::store::products_json`).
#[derive(Clone, Debug, Deserialize)]
pub struct Sold {
    pub id: String,
    pub title: String,
    pub about: String,
    /// `unlock`, `consumable` or `subscription`.
    pub kind: String,
    pub group: Option<String>,
    pub period: Option<String>,
    pub test_price: String,
    pub retired: bool,
}

/// A period as ISO 8601 and as words.
fn period(sold: &Sold) -> (&'static str, &'static str) {
    match sold.period.as_deref() {
        Some("week") => ("P1W", "1 week"),
        Some("quarter") => ("P3M", "3 months"),
        Some("half_year") => ("P6M", "6 months"),
        Some("year") => ("P1Y", "1 year"),
        _ => ("P1M", "1 month"),
    }
}

/// The text of a `.storekit` file for `products`, retired ones included, since their owners keep them.
pub fn storekit_file(products: &[Sold]) -> Result<String> {
    let mut once = Vec::new();
    let mut groups: Vec<(&str, Vec<Value>)> = Vec::new();
    for (at, sold) in products.iter().enumerate() {
        let price = sold
            .test_price
            .trim_start_matches(|c: char| !c.is_ascii_digit());
        ensure!(
            price.parse::<f64>().is_ok(),
            "product {:?}: the test price {:?} is not a price such as \"$4.99\"",
            sold.id,
            sold.test_price
        );
        let mut product = json!({
            "displayPrice": price,
            "familyShareable": false,
            "internalID": (6_000_000_001_u64 + at as u64).to_string(),
            "localizations": [
                { "description": sold.about, "displayName": sold.title, "locale": "en_US" }
            ],
            "productID": sold.id,
            "referenceName": sold.id,
        });
        match sold.kind.as_str() {
            "unlock" => product["type"] = json!("NonConsumable"),
            "consumable" => product["type"] = json!("Consumable"),
            "subscription" => {
                let name = sold.group.as_deref().unwrap_or_default();
                let group = match groups.iter().position(|(g, _)| *g == name) {
                    Some(group) => group,
                    None => {
                        groups.push((name, Vec::new()));
                        groups.len() - 1
                    }
                };
                product["type"] = json!("RecurringSubscription");
                product["recurringSubscriptionPeriod"] = json!(period(sold).0);
                product["subscriptionGroupID"] = json!(group_id(group));
                product["groupNumber"] = json!(groups[group].1.len() + 1);
                product["adHocOffers"] = json!([]);
                product["codeOffers"] = json!([]);
                groups[group].1.push(product);
                continue;
            }
            other => bail!("product {:?}: unknown kind {other:?}", sold.id),
        }
        once.push(product);
    }
    let groups: Vec<Value> = groups
        .into_iter()
        .enumerate()
        .map(|(at, (name, subscriptions))| {
            json!({ "id": group_id(at), "localizations": [], "name": name, "subscriptions": subscriptions })
        })
        .collect();
    let file = json!({
        "identifier": "A1B2C3D4",
        "nonRenewingSubscriptions": [],
        "products": once,
        "settings": {},
        "subscriptionGroups": groups,
        "version": { "major": 2, "minor": 0 },
    });
    Ok(serde_json::to_string_pretty(&file)? + "\n")
}

fn group_id(at: usize) -> String {
    (21_000_001 + at).to_string()
}

/// What is left to enter for the app `identifier`.
pub fn checklist(identifier: &str, products: &[Sold]) -> String {
    let mut text = format!(
        "In App Store Connect, for the app {identifier} (Apps > your app > Monetization), enter these, with the \
         product ids exactly as written:\n"
    );
    for sold in products.iter().filter(|p| !p.retired) {
        let kind = match sold.kind.as_str() {
            "unlock" => "Non-Consumable".to_string(),
            "consumable" => "Consumable".to_string(),
            _ => format!(
                "Auto-Renewable Subscription, group {}, {}",
                sold.group.as_deref().unwrap_or_default(),
                period(sold).1
            ),
        };
        // Writing into a String cannot fail.
        let _ = writeln!(
            text,
            "  {} ({kind}): {:?}, {:?}",
            sold.id, sold.title, sold.about
        );
    }
    text.push_str(
        "Also: sign the Paid Apps agreement, give each product a price and a review screenshot, and keep the \
         In-App Purchase capability on the app ID. Nothing was created in any account.\n",
    );
    text
}

/// What is left to enter in Play Console for the app `application`.
pub fn play_checklist(application: &str, products: &[Sold]) -> String {
    let mut text = format!(
        "In Play Console, for the app {application} (Monetize with Play > Products), enter these, with the product ids \
         exactly as written, and activate each:\n"
    );
    for sold in products.iter().filter(|p| !p.retired) {
        let kind = match sold.kind.as_str() {
            // Google does not tell the two apart: the game says which one is used up.
            "unlock" | "consumable" => "One-time product with one purchase option, Buy".to_string(),
            _ => format!(
                "Subscription with one auto-renewing base plan, {}",
                period(sold).1
            ),
        };
        // Writing into a String cannot fail.
        let _ = writeln!(
            text,
            "  {} ({kind}): {:?}, {:?}",
            sold.id, sold.title, sold.about
        );
    }
    text.push_str(
        "Play Console takes products only after a build with the billing library is on a track; internal testing is \
         enough. Add your testers as license testers too, or they pay real money. Nothing was created in any account.\n",
    );
    text
}

/// A list of `package`'s, asked of its binary: with the variable `env` set to a file, the binary writes it there.
pub(crate) fn list_of(root: &Path, package: &str, env: &str) -> Result<String> {
    let file = std::env::temp_dir().join(format!("{env}-{}-{package}.json", std::process::id()));
    let status = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
        .current_dir(root)
        .args(["run", "--locked", "-p", package, "--bin", package])
        .env(env, &file)
        .env("LINTERNA_NO_DEVICES", "1")
        .status()
        .context("could not start cargo")?;
    ensure!(
        status.success(),
        "{package} did not give its list ({status})"
    );
    let text = fs::read_to_string(&file).with_context(|| {
        format!("{package} wrote no list; does it play with `linterna::Play::run`?")
    })?;
    fs::remove_file(&file)?;
    Ok(text)
}

/// Writes the `.storekit` file into `ios/<Name>/`, and into `mac/<Name>/` if the game has one. Returns the files.
pub fn run(root: &Path, package: &str) -> Result<Vec<PathBuf>> {
    let metadata = cargo_metadata(root)?;
    let services = &package_entry(&metadata, package)?["metadata"]["linterna"]["services"];
    let sells = apple_store::sells(Some(services));
    let products: Vec<Sold> = serde_json::from_str(&list_of(root, package, ENV)?)?;
    ensure!(
        !products.is_empty(),
        "{package} sells nothing: `Game::products` is empty"
    );
    let file = storekit_file(&products)?;
    let name: String = display_name(package).replace(' ', "");
    let mut written = Vec::new();
    for platform in ["ios", "mac"] {
        let dir = root.join(platform).join(&name);
        if platform == "ios" || dir.is_dir() {
            fs::create_dir_all(&dir)?;
            fs::write(dir.join(STOREKIT_FILE), &file)?;
            written.push(dir.join(STOREKIT_FILE));
        }
    }
    for path in &written {
        println!("wrote {}", path.display());
    }
    if !sells {
        println!(
            "Add `services = [\"store\"]` under [package.metadata.linterna] in {package}'s manifest, or the app \
             will have no store."
        );
    }
    println!(
        "Now write the project again, so that its scheme uses the file: `cargo xtask ios {package} --xcode`."
    );
    print!("{}", checklist(&ios_bundle_identifier(package), &products));
    let application = application_id_from_metadata(&metadata, package)?;
    print!("\n{}", play_checklist(&application, &products));
    Ok(written)
}
