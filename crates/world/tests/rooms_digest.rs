use std::path::PathBuf;

use world::rooms::{Recipe, SweepReport, TemplateSet, generate, sweep};
use world::{Tile, TileCoord};

fn fixtures() -> (TemplateSet, Recipe) {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/rooms");
    let set = TemplateSet::load_dir(&dir).unwrap();
    let json = std::fs::read_to_string(dir.join("crypt.recipe.json")).unwrap();
    (set, Recipe::from_json(&json).unwrap())
}

#[test]
fn golden_digests_pin_the_fixture_levels() {
    // Without decoration passes, which have their own golden digests in `rooms_decor`.
    let (set, mut recipe) = fixtures();
    recipe.decor.clear();
    let digests: Vec<String> = (1..=3)
        .map(|seed| generate(&set, &recipe, seed).unwrap().digest().to_hex())
        .collect();
    assert_eq!(
        digests,
        ["eb4e9672aecc2d68", "e342f4eaf2de2c38", "f57dc8fc5301c66c"]
    );
}

#[test]
fn digests_and_summaries_repeat_and_change_with_the_level() {
    let (set, recipe) = fixtures();
    let a = generate(&set, &recipe, 12).unwrap();
    let b = generate(&set, &recipe, 12).unwrap();
    assert_eq!(a.digest(), b.digest());
    assert_eq!(a.summary(), b.summary());
    assert_ne!(a.digest(), generate(&set, &recipe, 13).unwrap().digest());
    let mut c = generate(&set, &recipe, 12).unwrap();
    let at = TileCoord {
        x: c.bounds.min.x + 3,
        y: c.bounds.min.y + 3,
    };
    c.tiles.set(
        at,
        Tile {
            id: 9,
            solid: true,
            opaque: true,
        },
    );
    assert_ne!(c.digest(), a.digest(), "a tile");
    let mut d = generate(&set, &recipe, 12).unwrap();
    let picked = d.objects.iter_mut().find(|o| o.pick.is_some()).unwrap();
    picked.pick = Some("something else".into());
    assert_ne!(d.digest(), a.digest(), "a table pick");
    let mut e = generate(&set, &recipe, 12).unwrap();
    e.objects[0]
        .properties
        .insert("extra".into(), world::import::PropertyValue::Int(1 << 40));
    assert_ne!(e.digest(), a.digest(), "an object property");
}

#[test]
fn the_summary_has_the_documented_keys_in_order() {
    let (set, recipe) = fixtures();
    let level = generate(&set, &recipe, 5).unwrap();
    let summary = level.summary();
    let text = serde_json::to_string(&summary).unwrap();
    let keys: Vec<&String> = summary.as_object().unwrap().keys().collect();
    let expected = [
        "attempt", "bounds", "digest", "exit", "links", "objects", "recipe", "rooms", "seed",
        "start", "stats", "sub_seed",
    ];
    assert_eq!(keys, expected);
    assert!(text.starts_with(r#"{"attempt":"#), "{text}");
    let parsed: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(parsed, summary);
    assert_eq!(summary["digest"], level.digest().to_hex());
    assert_eq!(summary["digest"].as_str().unwrap().len(), 16);
    assert_eq!(summary["recipe"], "crypt");
    assert_eq!(
        summary["rooms"].as_array().unwrap().len(),
        level.rooms.len()
    );
    assert_eq!(
        summary["objects"].as_array().unwrap().len(),
        level.objects.len()
    );
    let start = level.start.unwrap();
    assert_eq!(summary["start"], serde_json::json!([start.x, start.y]));
    let room = &summary["rooms"][0];
    let room_keys: Vec<&String> = room.as_object().unwrap().keys().collect();
    let expected = [
        "depth",
        "main_path",
        "node",
        "parent",
        "rect",
        "required",
        "tag",
        "template",
        "variants",
    ];
    assert_eq!(room_keys, expected);
    assert_eq!(room["parent"], serde_json::Value::Null);
    let object_keys: Vec<&String> = summary["objects"][0].as_object().unwrap().keys().collect();
    assert_eq!(
        object_keys,
        ["cell", "class", "kind", "name", "pick", "room"]
    );
    let stats = summary["stats"].as_object().unwrap();
    assert_eq!(stats["rooms"], level.stats.rooms);
    assert_eq!(stats["path_steps"], level.stats.path_steps.unwrap());
}

#[test]
fn a_sweep_counts_successes_failures_and_statistics() {
    let (set, recipe) = fixtures();
    let report = sweep(&set, &recipe, 0..50);
    assert_eq!((report.seeds, report.ok), (50, 50));
    assert!(report.failed.is_empty());
    let levels: Vec<_> = (0..50)
        .map(|s| generate(&set, &recipe, s).unwrap())
        .collect();
    let stat = |f: &dyn Fn(&world::rooms::Level) -> u32| {
        let v: Vec<u32> = levels.iter().map(f).collect();
        [
            *v.iter().min().unwrap(),
            *v.iter().max().unwrap(),
            v.iter().sum(),
        ]
    };
    assert_eq!(report.attempts, stat(&|l| l.stats.attempts));
    assert_eq!(report.rooms, stat(&|l| l.stats.rooms));
    assert_eq!(report.dead_ends, stat(&|l| l.stats.dead_ends));
    assert_eq!(report.path_steps, stat(&|l| l.stats.path_steps.unwrap()));
    let tags: Vec<&String> = report.tags.keys().collect();
    assert_eq!(
        tags,
        [
            "combat", "corridor", "entrance", "exit", "secret", "shop", "treasure"
        ]
    );
    assert_eq!(report.tags["entrance"], [1, 1, 50]);
    assert_eq!(
        report.tags["secret"][0], 0,
        "some levels have no secret room"
    );
    let json = report.summary();
    assert_eq!(json["seeds"], 50);
    assert_eq!(json["rooms"], serde_json::json!(report.rooms));

    let mut cramped = recipe.clone();
    cramped.bounds = [20, 12];
    cramped.max_attempts = 3;
    let report = sweep(&set, &cramped, 7..10);
    assert_eq!((report.seeds, report.ok), (3, 0));
    let seeds: Vec<u32> = report.failed.iter().map(|f| f.0).collect();
    assert_eq!(seeds, [7, 8, 9]);
    assert!(
        report.failed[0]
            .1
            .contains("no layout for seed 7 in 3 attempts"),
        "{}",
        report.failed[0].1
    );
    assert_eq!(
        SweepReport {
            seeds: 3,
            failed: report.failed.clone(),
            ..SweepReport::default()
        },
        report
    );
}
