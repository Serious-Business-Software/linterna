use serde_json::{Value, json};
use world::rooms::{DecorMask, DecorOn, DecorPass, Movement, Platformer, Recipe, RoomError};

const FIXTURE: &str = include_str!("data/rooms/crypt.recipe.json");

fn minimal() -> Value {
    json!({
        "version": 1,
        "name": "tiny",
        "movement": {"mode": "none"},
        "main": [{"tag": "entrance"}, {"tag": "exit"}]
    })
}

fn refused(recipe: Value, field: &str) {
    match Recipe::from_json(&recipe.to_string()) {
        Err(RoomError::Recipe { field: f, message }) => {
            assert!(
                f.contains(field) || message.contains(field),
                "{f}: {message} should name {field:?}"
            );
        }
        other => panic!("expected a refusal naming {field:?}, got {other:?}"),
    }
}

fn with(path: &str, value: Value) -> Value {
    let mut r = minimal();
    *r.pointer_mut(path).unwrap_or_else(|| panic!("no {path}")) = value;
    r
}

#[test]
fn the_fixture_recipe_parses_with_every_field() {
    let r = Recipe::from_json(FIXTURE).unwrap();
    assert_eq!((r.version, r.name.as_str()), (1, "crypt"));
    assert_eq!(r.require_tags, ["crypt"]);
    assert_eq!(
        r.movement,
        Movement::Platformer(Platformer {
            jump_height: 3,
            jump_distance: 4,
            dash: 0,
            wall_jump: false,
            height: 2
        })
    );
    let main: Vec<_> = r.main.iter().map(|s| (s.tag.as_str(), s.count)).collect();
    assert_eq!(
        main,
        [("entrance", [1, 1]), ("combat", [3, 5]), ("exit", [1, 1])]
    );
    let c = r.corridors.as_ref().unwrap();
    assert_eq!(
        (c.tag.as_str(), c.chance, c.max_run),
        ("corridor", [1, 3], 1)
    );
    assert_eq!(r.branches.len(), 3);
    assert_eq!(r.branches[0].filler.as_deref(), Some("corridor"));
    assert_eq!(r.branches[0].depth, [1, 2]);
    assert!(r.branches[1].required);
    assert!(!r.branches[2].required);
    assert_eq!(r.branches[2].from, ["combat", "corridor"]);
    assert!(r.two_way);
    assert_eq!(r.require[0].count, [3, 5]);
    assert_eq!((r.bounds, r.max_attempts), ([512, 256], 64));
    assert_eq!(r.tables["crypt_enemies"].len(), 3);
    assert_eq!(r.tables["crypt_loot"][0].value, "coin");
    assert_eq!(r.tables["crypt_loot"][0].weight, 4);
    assert_eq!(
        r.decor[0],
        DecorPass::Scatter {
            layer: "decor".into(),
            tiles: vec![40, 41, 42],
            chance: [1, 6],
            on: DecorOn::Floor
        }
    );
    assert_eq!(
        r.decor[1],
        DecorPass::Autotile {
            layer: "terrain".into(),
            mask: DecorMask::Blob,
            first: 16
        }
    );
}

#[test]
fn defaults_fill_what_a_recipe_leaves_out() {
    let r = Recipe::from_json(&minimal().to_string()).unwrap();
    assert_eq!(r.movement, Movement::None);
    assert!(r.require_tags.is_empty() && r.branches.is_empty() && r.require.is_empty());
    assert!(r.corridors.is_none() && r.tables.is_empty() && r.decor.is_empty());
    assert!(r.two_way);
    assert_eq!((r.bounds, r.max_attempts), ([1024, 1024], 64));
    assert_eq!(r.main[0].count, [1, 1]);
    let p = Recipe::from_json(
        &with(
            "/movement",
            json!({"mode": "platformer", "jump_height": 2, "jump_distance": 3}),
        )
        .to_string(),
    )
    .unwrap();
    assert_eq!(
        p.movement,
        Movement::Platformer(Platformer {
            jump_height: 2,
            jump_distance: 3,
            dash: 0,
            wall_jump: false,
            height: 1
        })
    );
    let top = Recipe::from_json(&with("/movement", json!({"mode": "top_down"})).to_string());
    assert_eq!(top.unwrap().movement, Movement::TopDown);
}

#[test]
fn malformed_recipes_are_refused_naming_the_field() {
    let mut extra = minimal();
    extra["colour"] = json!("red");
    refused(extra, "colour");
    refused(with("/version", json!(1.5)), "floating point");
    refused(with("/version", json!(2)), "version");
    refused(
        with(
            "/main",
            json!([{"tag": "entrance"}, {"tag": "combat", "count": [4, 2]}, {"tag": "exit"}]),
        ),
        "main[1].count",
    );
    refused(
        with(
            "/main",
            json!([{"tag": "entrance", "count": [1, 2]}, {"tag": "exit"}]),
        ),
        "main[0].count",
    );
    refused(
        with(
            "/main",
            json!([{"tag": "entrance"}, {"tag": "exit", "count": [0, 1]}]),
        ),
        "main[1].count",
    );
    refused(with("/main", json!([])), "main");
    refused(
        with("/main", json!([{"tag": "boss", "count": [1, 2]}])),
        "main[0].count",
    );
    let mut branch = minimal();
    branch["branches"] = json!([{"tag": "shop", "from": ["entrance"], "depth": [1, 3]}]);
    refused(branch, "branches[0].filler");
    let mut from = minimal();
    from["branches"] = json!([{"tag": "shop", "from": []}]);
    refused(from, "branches[0].from");
    let mut huge = minimal();
    huge["main"] =
        json!([{"tag": "entrance"}, {"tag": "combat", "count": [1, 200]}, {"tag": "exit"}]);
    huge["corridors"] = json!({"tag": "corridor", "chance": [1, 2]});
    refused(huge, "256");
    let mut chance = minimal();
    chance["corridors"] = json!({"tag": "corridor", "chance": [1, 0]});
    refused(chance, "corridors.chance");
    let mut run = minimal();
    run["corridors"] = json!({"tag": "corridor", "chance": [1, 2], "max_run": 9});
    refused(run, "corridors.max_run");
    let mut attempts = minimal();
    attempts["max_attempts"] = json!(1001);
    refused(attempts, "max_attempts");
    let mut bounds = minimal();
    bounds["bounds"] = json!([4097, 10]);
    refused(bounds.clone(), "bounds");
    bounds["bounds"] = json!([2048, 1024]);
    assert!(
        Recipe::from_json(&bounds.to_string()).is_ok(),
        "no movement check, no cell cap"
    );
    bounds["movement"] = json!({"mode": "top_down"});
    refused(bounds, "bounds");
    refused(
        with(
            "/movement",
            json!({"mode": "platformer", "jump_height": 9, "jump_distance": 3}),
        ),
        "movement.jump_height",
    );
    refused(
        with(
            "/movement",
            json!({"mode": "platformer", "jump_height": 2, "jump_distance": 3, "height": 5}),
        ),
        "movement.height",
    );
    refused(
        with(
            "/movement",
            json!({"mode": "platformer", "jump_height": 2, "jump_distance": 3, "fly": true}),
        ),
        "fly",
    );
    refused(with("/movement", json!({"mode": "swim"})), "swim");
    let mut table = minimal();
    table["tables"] = json!({"loot": [{"value": "coin", "weight": 0}]});
    refused(table, "tables.loot");
    let mut decor = minimal();
    decor["decor"] =
        json!([{"pass": "scatter", "layer": "d", "tiles": [], "chance": [1, 2], "on": "floor"}]);
    refused(decor, "decor[0]");
    let mut require = minimal();
    require["require"] = json!([{"tag": "combat", "count": [3, 1]}]);
    refused(require, "require[0].count");
}
