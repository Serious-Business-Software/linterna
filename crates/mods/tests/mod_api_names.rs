//! MD-9a: a game's mod API names follow one grammar and are unique (mods and runtime content contract, rule 18).

use mods::{ModApi, ModLimits};

#[test]
#[should_panic(expected = "must be 1 to 32 of a-z, 0-9 and _")]
fn an_uppercase_name_panics() {
    let _ = ModApi::new(1).fact("PlayerX", "");
}

#[test]
#[should_panic(expected = "must be 1 to 32 of a-z, 0-9 and _")]
fn a_long_name_panics() {
    let _ = ModApi::new(1).command(&"a".repeat(33), &[], "");
}

#[test]
#[should_panic(expected = "declared twice")]
fn a_duplicate_fact_panics() {
    let _ = ModApi::new(1).fact("x", "").fact("x", "");
}

#[test]
#[should_panic(expected = "declared twice")]
fn a_duplicate_column_panics() {
    let _ = ModApi::new(1).table("t", &["a", "a"], 1, "");
}

#[test]
#[should_panic(expected = "\"len\" is reserved")]
fn the_column_len_is_reserved() {
    let _ = ModApi::new(1).table("t", &["len"], 1, "");
}

#[test]
#[should_panic(expected = "\"memory\" is reserved")]
fn the_hook_memory_is_reserved() {
    let _ = ModApi::new(1).hook("memory", &[], false, "");
}

#[test]
#[should_panic(expected = "at most 4 entries")]
fn five_parameters_panic() {
    let _ = ModApi::new(1).command("c", &["a", "b", "c", "d", "e"], "");
}

#[test]
#[should_panic(expected = "between 1 and ModLimits::MAX")]
fn limits_past_the_maximum_panic() {
    let _ = ModApi::new(1).limits(ModLimits {
        memory_pages: 65,
        ..ModLimits::DEFAULT
    });
}

#[test]
fn names_in_different_kinds_may_repeat() {
    let api = ModApi::new(1)
        .fact("x", "")
        .command("x", &["x"], "")
        .table("x", &["x"], 1, "")
        .hook("x", &["x"], false, "");
    assert_eq!(api.fact_index("x"), Some(0));
}
