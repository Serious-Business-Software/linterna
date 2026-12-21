//! A Mac has a `java` that only says no Java is installed, and Gradle refuses an old one, so the builder runs what it
//! finds and reads the version.

use build_android::Android;
use builders::{Builder, conformance};
use std::process::Command;

/// Whether the builder asks for Java when the Java it finds does `script`. The question is asked in a process of its
/// own, whose `JAVA_HOME` holds the script.
fn asks_for_java(name: &str, script: &str) -> bool {
    let home = std::env::temp_dir().join(format!("build-android-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(home.join("bin")).unwrap();
    let java = home.join("bin/java");
    std::fs::write(&java, format!("#!/bin/sh\n{script}\n")).unwrap();
    let opened = Command::new("chmod").arg("755").arg(&java).status();
    assert!(opened.unwrap().success());
    let made = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "the_question", "--nocapture"])
        .env("JAVA_HOME", &home)
        .env("BUILD_ANDROID_JAVA", home.join("game"))
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&home);
    let text = String::from_utf8_lossy(&made.stdout).to_string();
    assert!(made.status.success(), "{text}");
    assert!(text.contains("asks for Java: "), "{text}");
    text.contains("asks for Java: true")
}

/// Asked by [`asks_for_java`]; on its own it has nothing to ask.
#[test]
fn the_question() {
    let Some(dir) = std::env::var_os("BUILD_ANDROID_JAVA") else {
        return;
    };
    let game = conformance::sample_game(dir.as_ref()).unwrap();
    let needs = Android.needs(&game, &game.release(false).unwrap());
    let asked = needs.iter().any(|n| n.what.contains("Java"));
    println!("asks for Java: {asked}");
}

#[test]
fn a_java_that_does_not_run_or_is_too_old_is_not_enough() {
    let missing = "echo 'Unable to locate a Java Runtime.' >&2; exit 1";
    assert!(asks_for_java("java-stub", missing));
    let old = "echo 'openjdk version \"11.0.21\" 2023-10-17' >&2";
    assert!(asks_for_java("java-11", old));
    let ancient = "echo 'java version \"1.8.0_392\"' >&2";
    assert!(asks_for_java("java-8", ancient));
}

#[test]
fn java_17_or_later_is_enough() {
    let first = "echo 'openjdk version \"17\" 2021-09-14' >&2";
    assert!(!asks_for_java("java-17", first));
    let noisy =
        "echo 'Picked up JAVA_TOOL_OPTIONS: -Xmx1g' >&2; echo 'openjdk version \"21.0.5\"' >&2";
    assert!(!asks_for_java("java-21", noisy));
}
