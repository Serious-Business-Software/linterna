//! A game whose manifest lists the `store` service gets Google Play in its Android project (GS-17): the library, the
//! Kotlin file and the hooks in the activity. Other games' projects have none of it.

use devtools::android_gradle::{AndroidProject, write_project};
use devtools::android_services::AndroidServices;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

const LIBRARY: &str = "    implementation(\"com.android.billingclient:billing:9.2.1\")\n";

/// A repository with one game in it, and an engine for the project to point at.
fn repo(services: &str) -> PathBuf {
    static CALLS: AtomicU32 = AtomicU32::new(0);
    let n = CALLS.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("android-store-{}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    for (path, text) in [
        ("src/main.rs", "fn main() {}\n"),
        ("crates/linterna/Cargo.toml", ""),
    ] {
        let path = dir.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    set(&dir, services);
    dir
}

fn set(root: &Path, services: &str) {
    let manifest = format!(
        "[package]\nname = \"shop\"\nversion = \"1.0.0\"\nedition = \"2024\"\n[package.metadata.linterna]\n\
         android_application_id = \"dev.example.shop\"\nservices = {services}\n[workspace]\nexclude = [\"crates\"]\n"
    );
    fs::write(root.join("Cargo.toml"), manifest).unwrap();
}

/// The project's Kotlin files, sorted.
fn kotlin(dir: &Path) -> Vec<String> {
    let folder = fs::read_dir(dir.join("app/src/main/kotlin/dev/example/shop")).unwrap();
    let mut names: Vec<_> = folder
        .map(|file| file.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn a_game_that_sells_gets_the_library_the_file_and_the_hooks() {
    let dir = write_project(&repo("[\"store\"]"), "shop", None).unwrap();
    assert_eq!(
        kotlin(&dir),
        ["LinternaService.kt", "LinternaStore.kt", "MainActivity.kt"]
    );
    let read = |path: &str| fs::read_to_string(dir.join(path)).unwrap();
    let gradle = read("app/build.gradle.kts");
    assert_eq!(gradle.matches(LIBRARY).count(), 1, "{gradle}");
    let activity = read("app/src/main/kotlin/dev/example/shop/MainActivity.kt");
    for hook in [
        "    private external fun nativeServiceMessage(service: String, message: String)\n",
        "            \"google-play\" to LinternaStore(this) { nativeServiceMessage(\"google-play\", it) },\n",
        "    @Keep\n    fun hasService(service: String): Boolean = service in setOf(\"google-play\")\n",
        "services.value.values.forEach { it.resumed() }",
        "services.value.values.forEach { it.close() }",
    ] {
        assert_eq!(activity.matches(hook).count(), 1, "{hook}");
    }
    assert!(!activity.contains("{SERVICE") && !activity.contains("{ENTRIES}"));
    let store = read("app/src/main/kotlin/dev/example/shop/LinternaStore.kt");
    assert!(store.starts_with("package dev.example.shop\n"), "{store}");
    let manifest = read("app/src/main/AndroidManifest.xml");
    assert!(!manifest.contains("BILLING") && !manifest.contains("INTERNET"));
}

#[test]
fn a_game_that_stops_selling_loses_them_again() {
    let root = repo("[\"store\"]");
    let dir = write_project(&root, "shop", None).unwrap();
    set(&root, "[]");
    write_project(&root, "shop", None).unwrap();
    assert_eq!(kotlin(&dir), ["MainActivity.kt"]);
}

#[test]
fn a_game_without_services_has_no_trace_of_them() {
    let plain = AndroidProject::new(
        "shop",
        "dev.example.shop",
        Path::new("/work/shop"),
        Path::new("/work/linterna"),
        false,
    );
    for text in [
        plain.main_activity_kt(),
        plain.app_build_gradle_kts(),
        plain.proguard_rules(),
        plain.android_manifest(),
        plain.strings_xml(),
    ] {
        assert!(!text.to_lowercase().contains("service_"), "{text}");
        assert!(!text.contains("nativeServiceMessage") && !text.contains("billing"));
    }
    let activity = plain.main_activity_kt();
    assert!(activity.contains("nanos: Long)\n\n    private data class PadState("));
    assert!(activity.contains("        listenToMotion()\n    }\n\n    override fun onPause()"));
    assert!(activity.contains("        }\n        super.onDestroy()\n"));
    let same = plain.with_services(AndroidServices::default());
    assert_eq!(same.main_activity_kt(), activity);
}

#[test]
fn the_store_file_keeps_googles_rules() {
    let dir = write_project(&repo("[\"store\"]"), "shop", None).unwrap();
    let file = dir.join("app/src/main/kotlin/dev/example/shop/LinternaStore.kt");
    let source = fs::read_to_string(file).unwrap();
    let function = |start: &str| {
        let rest = &source[source.find(start).unwrap_or_else(|| panic!("no {start:?}"))..];
        rest[..rest.find("\n\n").unwrap_or(rest.len())].to_string()
    };
    // Nothing that is pending or suspended is ever given to the player.
    let counts = function("private fun counts(purchase: Purchase)");
    assert!(counts.contains("PurchaseState.PURCHASED && !purchase.isSuspended"));
    assert!(function("private fun tellHeld()").contains("held.filter { counts(it) }"));
    assert!(function("override fun onPurchasesUpdated(").contains("if (counts(purchase))"));
    // An error never removes what is owned.
    let refresh = function("private fun refresh(");
    assert!(refresh.contains("if (worked) tellHeld()"), "{refresh}");
    // Only what the Rust side has recorded is finished.
    assert_eq!(source.matches("client.consumeAsync(").count(), 1);
    assert_eq!(source.matches("client.acknowledgePurchase(").count(), 1);
    assert_eq!(
        source.matches(" finish(").count(),
        2,
        "its definition and one call"
    );
}
