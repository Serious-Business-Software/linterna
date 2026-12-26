//! A game with leaderboards whose manifest has a `play_games` table gets Google Play Games in its Android project
//! (GS-19): the library, the Kotlin files, Google's ids, and the start of the library before the activity.

use devtools::android_gradle::write_project;
use devtools::android_social::PlayGames;
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

const GAMES: &str = "services = [\"social\"]\n[package.metadata.linterna.play_games]\napp_id = \"123456789012\"\n\
    achievements = { first_win = \"CgkI_win\" }\n";

/// A repository with one game in it, and an engine for the project to point at.
fn repo(settings: &str) -> PathBuf {
    static CALLS: AtomicU32 = AtomicU32::new(0);
    let n = CALLS.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("android-games-{}-{n}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    for (path, text) in [
        ("src/main.rs", "fn main() {}\n"),
        ("crates/linterna/Cargo.toml", ""),
    ] {
        let path = dir.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    set(&dir, settings);
    dir
}

fn set(root: &Path, settings: &str) {
    let manifest = format!(
        "[package]\nname = \"chart\"\nversion = \"1.0.0\"\nedition = \"2024\"\n[workspace]\nexclude = [\"crates\"]\n\
         [package.metadata.linterna]\nandroid_application_id = \"dev.example.chart\"\n{settings}"
    );
    fs::write(root.join("Cargo.toml"), manifest).unwrap();
}

/// The project's Kotlin files, sorted.
fn kotlin(dir: &Path) -> Vec<String> {
    let folder = fs::read_dir(dir.join("app/src/main/kotlin/dev/example/chart")).unwrap();
    let mut names: Vec<_> = folder
        .map(|file| file.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn a_game_with_leaderboards_gets_the_library_the_files_and_the_ids() {
    let dir = write_project(&repo(GAMES), "chart", None).unwrap();
    let read = |path: &str| fs::read_to_string(dir.join(path)).unwrap();
    assert_eq!(
        kotlin(&dir),
        [
            "LinternaApplication.kt",
            "LinternaPlayGames.kt",
            "LinternaPlayGamesIds.kt",
            "LinternaService.kt",
            "MainActivity.kt"
        ]
    );
    let gradle = read("app/build.gradle.kts");
    assert!(gradle.contains("(\"com.google.android.gms:play-services-games-v2:22.1.0\")\n"));
    assert!(!gradle.contains("billing"), "{gradle}");
    let manifest = read("app/src/main/AndroidManifest.xml");
    assert!(
        manifest.contains("    <application\n        android:name=\".LinternaApplication\"\n"),
        "{manifest}"
    );
    assert!(manifest.contains("android:value=\"@string/play_games_app_id\" />\n        <activity"));
    let strings = read("app/src/main/res/values/strings.xml");
    assert!(strings.contains(">123456789012</string>"), "{strings}");
    let ids = read("app/src/main/kotlin/dev/example/chart/LinternaPlayGamesIds.kt");
    assert!(ids.starts_with("package dev.example.chart\n"), "{ids}");
    assert!(
        ids.contains("    \"first_win\" to \"CgkI_win\",\n"),
        "{ids}"
    );
    assert!(ids.contains("linternaBoardIds = mapOf<String, String>(\n)\n"));
    let activity = read("app/src/main/kotlin/dev/example/chart/MainActivity.kt");
    assert!(activity.contains("\"play-games\" to LinternaPlayGames(this) {"));
    assert!(activity.contains("service in setOf(\"play-games\")\n"));
}

#[test]
fn it_goes_beside_the_store_and_away_again() {
    let root = repo(&GAMES.replace("[\"social\"]", "[\"store\", \"social\"]"));
    let dir = write_project(&root, "chart", None).unwrap();
    assert_eq!(kotlin(&dir).len(), 6);
    let activity = dir.join("app/src/main/kotlin/dev/example/chart/MainActivity.kt");
    let activity = fs::read_to_string(activity).unwrap();
    assert!(activity.contains("setOf(\"google-play\", \"play-games\")"));
    set(&root, "services = [\"social\"]\n");
    write_project(&root, "chart", None).unwrap();
    assert_eq!(
        kotlin(&dir),
        ["MainActivity.kt"],
        "without a number from Play Console there is no Play Games"
    );
    let manifest = fs::read_to_string(dir.join("app/src/main/AndroidManifest.xml")).unwrap();
    assert!(!manifest.contains("LinternaApplication") && !manifest.contains("APP_ID"));
}

#[test]
fn both_services_leave_the_sensors_the_insets_and_the_resizing_in_place() {
    let root = repo(&GAMES.replace("[\"social\"]", "[\"store\", \"social\"]"));
    let dir = write_project(&root, "chart", None).unwrap();
    let read = |path: &str| fs::read_to_string(dir.join(path)).unwrap();
    let activity = read("app/src/main/kotlin/dev/example/chart/MainActivity.kt");
    let manifest = read("app/src/main/AndroidManifest.xml");
    for (file, once) in [
        (&activity, "WindowInsetsCompat.Type.captionBar()"),
        (&activity, "override fun onResume() {"),
        (&activity, "override fun onDestroy() {"),
        (&activity, "SensorManager ?: return"),
        (&activity, "values.forEach { it.resumed() }"),
        (&activity, "values.forEach { it.close() }"),
        (&manifest, "android:resizeableActivity=\"true\""),
        (&manifest, "android:name=\".LinternaApplication\""),
        (&manifest, "screenSize|smallestScreenSize|screenLayout"),
    ] {
        assert_eq!(file.matches(once).count(), 1, "{once} in {file}");
        assert!(!file.contains("{SERVICE"), "{file}");
    }
    let gradle = read("app/build.gradle.kts");
    assert_eq!(gradle.matches("    implementation(\"com.").count(), 2);
}

#[test]
fn a_mistake_in_the_table_names_its_key() {
    let read = |table: serde_json::Value| {
        PlayGames::of(&json!({"services": ["social"], "play_games": table}))
    };
    for (table, named) in [
        (json!({}), "play_games.app_id"),
        (json!({"app_id": "com.example"}), "play_games.app_id"),
        (json!({"app_id": 12}), "play_games.app_id"),
        (json!({"app_id": "1", "friends": "Why."}), "friends"),
        (
            json!({"app_id": "1", "leaderboards": {"points": "$x"}}),
            "play_games.leaderboards.points",
        ),
    ] {
        let error = read(table).unwrap_err().to_string();
        assert!(error.contains(named), "{error}");
    }
    let without = PlayGames::of(&json!({"services": ["store"], "play_games": {"app_id": "1"}}));
    assert_eq!(without.unwrap(), None);
}

#[test]
fn the_file_sends_only_what_the_signed_in_player_earned() {
    let dir = write_project(&repo(GAMES), "chart", None).unwrap();
    let file = dir.join("app/src/main/kotlin/dev/example/chart/LinternaPlayGames.kt");
    let source = fs::read_to_string(file).unwrap();
    // An error says nothing about who is there, so it must not hand what waits to the last player.
    assert_eq!(source.matches("signed_out").count(), 1);
    assert!(source.contains("                else -> answer(\"\\\"signed_out\\\"\")\n"));
    // Every answer to a list carries the ticket it was asked with.
    assert!(!source.contains("ended(\"load\""));
    for (answer, times) in [("tell(\"rows\"", 1), ("tell(\"no_rows\"", 1)] {
        let lines: Vec<_> = source.lines().filter(|l| l.contains(answer)).collect();
        assert_eq!(lines.len(), times);
        assert!(lines[0].contains("put(\"ticket\", list.getInt(\"ticket\"))"));
    }
    let sending = &source[source.find("private fun sending(").unwrap()..];
    let check = sending
        .find("task.result != sent.getString(\"player\")")
        .unwrap();
    assert!(check < sending.find("work()").unwrap());
    for call in [
        "unlockImmediate(",
        "setStepsImmediate(",
        "submitScoreImmediate(",
    ] {
        assert_eq!(source.matches(call).count(), 1);
        let line = source.lines().find(|l| l.contains(call)).unwrap();
        assert!(line.trim_start().contains("sending(sent) {"), "{line}");
    }
}
