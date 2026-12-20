use std::path::PathBuf;

use fixed::Fx;
use world::TileCoord;
use world::rooms::{
    Failure, GenError, Level, ROOMS_SALT, Recipe, RoomError, RoomTemplate, TemplateSet, attempt,
    generate, sub_seed,
};

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/rooms")
}

fn fixtures() -> (TemplateSet, Recipe) {
    let set = TemplateSet::load_dir(&dir()).unwrap();
    let json = std::fs::read_to_string(dir().join("crypt.recipe.json")).unwrap();
    (set, Recipe::from_json(&json).unwrap())
}

fn count(level: &Level, tag: &str) -> u32 {
    level.stats.rooms_by_tag.get(tag).copied().unwrap_or(0)
}

#[test]
fn the_fixture_recipe_generates_for_almost_every_seed() {
    let (set, recipe) = fixtures();
    assert_eq!(set.templates().len(), 20);
    let mut failed = Vec::new();
    for seed in 0..100 {
        let level = match generate(&set, &recipe, seed) {
            Ok(level) => level,
            Err(GenError::NoLayout {
                attempts,
                graph,
                placement,
                reach,
                ..
            }) => {
                assert_eq!(graph + placement + reach, attempts, "seed {seed}");
                failed.push(seed);
                continue;
            }
            Err(e) => panic!("seed {seed}: {e}"),
        };
        let s = &level.stats;
        assert!(
            s.attempts >= 1 && level.attempt == s.attempts - 1,
            "seed {seed}"
        );
        assert_eq!(level.sub_seed, sub_seed(seed, level.attempt));
        assert_eq!(
            (count(&level, "entrance"), count(&level, "exit")),
            (1, 1),
            "seed {seed}"
        );
        assert!((3..=5).contains(&count(&level, "combat")), "seed {seed}");
        assert_eq!(
            (count(&level, "shop"), count(&level, "treasure")),
            (1, 1),
            "seed {seed}"
        );
        assert!(count(&level, "secret") <= 1, "seed {seed}");
        assert_eq!(s.rooms as usize, level.rooms.len());
        assert_eq!(s.rooms_by_tag.values().sum::<u32>(), s.rooms);
        assert_eq!(
            s.main_rooms,
            level.rooms.iter().filter(|r| r.main_path).count() as u32
        );
        assert_eq!(
            s.max_depth,
            level.rooms.iter().map(|r| r.depth).max().unwrap()
        );
        assert!(
            s.dead_ends >= 2,
            "the shop and treasure branches end in dead ends"
        );
        assert!(level.start.is_some() && level.exit.is_some(), "seed {seed}");
        assert!(
            s.path_steps.is_some_and(|p| p > 0) && s.reachable_cells > 0,
            "seed {seed}"
        );
        for room in &level.rooms {
            let t = set
                .templates()
                .iter()
                .find(|t| t.id == room.template)
                .unwrap();
            assert!(
                t.tags.contains(&room.tag) && t.tags.contains("crypt"),
                "seed {seed}"
            );
        }
    }
    assert!(failed.len() <= 5);
    assert_eq!(failed, Vec::<u32>::new(), "the failing seeds are pinned");
}

#[test]
fn the_same_seed_gives_the_same_level() {
    let (set, recipe) = fixtures();
    for seed in [3, 40, 77] {
        let (a, b) = (
            generate(&set, &recipe, seed).unwrap(),
            generate(&set, &recipe, seed).unwrap(),
        );
        assert_eq!(
            (a.attempt, a.sub_seed, a.bounds),
            (b.attempt, b.sub_seed, b.bounds)
        );
        assert_eq!(a.rooms, b.rooms);
        assert_eq!(a.links, b.links);
        assert_eq!(a.objects, b.objects);
        assert_eq!((a.start, a.exit, &a.stats), (b.start, b.exit, &b.stats));
        let r = a.bounds;
        for y in r.min.y..r.min.y + r.size[1] as i32 {
            for x in r.min.x..r.min.x + r.size[0] as i32 {
                assert_eq!(
                    a.tiles.get(TileCoord { x, y }),
                    b.tiles.get(TileCoord { x, y })
                );
            }
        }
    }
    let other = generate(&set, &recipe, 4).unwrap();
    assert_ne!(generate(&set, &recipe, 3).unwrap().rooms, other.rooms);
}

/// The fixture's plain entrance and exit, with `change` applied to the exit.
fn pair(change: impl FnOnce(&mut RoomTemplate)) -> TemplateSet {
    let (set, _) = fixtures();
    let pick = |id: &str| set.templates().iter().find(|t| t.id == id).unwrap().clone();
    let mut exit = pick("exit_hall");
    change(&mut exit);
    TemplateSet::new(vec![pick("entrance_hall"), exit]).unwrap()
}

const PAIR: &str = r#"{
  "version": 1,
  "name": "pair",
  "movement": {"mode": "platformer", "jump_height": 3, "jump_distance": 4, "height": 2},
  "main": [{"tag": "entrance"}, {"tag": "exit"}],
  "bounds": [64, 32],
  "max_attempts": 7
}"#;

#[test]
fn an_exit_behind_a_ledge_too_high_fails_every_attempt_on_reach() {
    // A wall four tiles high (one more than jump_height) between the door and the exit waypoint.
    let set = pair(|t| {
        let solid = t.layers.iter_mut().find(|l| l.collision).unwrap();
        for y in 7..11 {
            solid.tiles[y * t.size[0] as usize + 8] = 1;
        }
    });
    let recipe = Recipe::from_json(PAIR).unwrap();
    let err = generate(&set, &recipe, 9).unwrap_err();
    let GenError::NoLayout {
        seed: 9,
        attempts: 7,
        graph: 0,
        placement: 0,
        reach: 7,
        last,
    } = &err
    else {
        panic!("{err}");
    };
    let Failure::Reach(why) = last else {
        panic!("{last}")
    };
    assert!(why.contains("room 1 (exit_hall)"), "{why}");
    assert!(err.to_string().contains("7 attempts"), "{err}");
    for k in 0..7 {
        assert_eq!(sub_seed(9, k), fixed::rand(9, k, 0, ROOMS_SALT));
        assert!(matches!(
            attempt(&set, &recipe, 9, k),
            Err(Failure::Reach(_))
        ));
    }
    assert_eq!(ROOMS_SALT, 0x524F_4F4D);
    assert!(
        generate(&pair(|_| {}), &recipe, 9).is_ok(),
        "the unchanged pair generates"
    );
}

#[test]
fn a_waypoint_the_player_cannot_stand_at_is_invalid_before_any_attempt() {
    let set = pair(|t| {
        let exit = t.objects.iter_mut().find(|o| o.name == "exit").unwrap();
        exit.x = Fx::ratio(31, 2);
    });
    let err = generate(&set, &Recipe::from_json(PAIR).unwrap(), 0).unwrap_err();
    let GenError::Invalid(RoomError::Recipe { field, message }) = &err else {
        panic!("{err}")
    };
    assert_eq!(field, "movement");
    assert!(
        message.contains("exit_hall") && message.contains("does not fit"),
        "{message}"
    );
    let none = PAIR.replace(
        r#""mode": "platformer", "jump_height": 3, "jump_distance": 4, "height": 2"#,
        r#""mode": "none""#,
    );
    let level = generate(&set, &Recipe::from_json(&none).unwrap(), 0).unwrap();
    assert_eq!((level.stats.path_steps, level.stats.attempts), (None, 1));
}
