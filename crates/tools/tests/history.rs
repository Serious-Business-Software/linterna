//! Conformance test 3 of the on-demand tools contract, the edit history (rules 6, 7 and 9).

use fixed::rand;
use serde_json::{Value, json};
use tools::{Edit, History, MAX_HISTORY, Tool};

const PATHS: [&str; 7] = [
    "/speed", "/jump", "/start", "/ratio", "/on", "/modes/1", "/a~1b/c",
];

fn tool() -> Tool {
    Tool::from_value(json!({"title": "T", "game": "g", "blocks": [
        {"number": "/speed", "as": "int"},
        {"slider": "/jump", "as": "fx_raw", "min": "0", "max": "1", "step": "0.01"},
        {"number": "/start", "as": "fx_text"},
        {"number": "/ratio", "as": "float"},
        {"toggle": "/on"},
        {"choice": "/modes/1", "options": ["easy", "hard", {"custom": 3}]},
        {"number": "/a~1b/c", "as": "int"}
    ]}))
    .unwrap()
}

fn config() -> Value {
    json!({
        "speed": 5, "jump": 27525, "start": "0.50", "ratio": 16.0, "on": true, "modes": ["easy", "hard"],
        "a/b": {"c": 1, "d": [1, 2]}, "other": "untouched"
    })
}

fn open() -> History {
    History::new(&tool(), &config(), &config()).unwrap()
}

fn edit(path: &str, old: Value, new: Value) -> Edit {
    Edit {
        path: path.into(),
        old,
        new,
    }
}

/// The whole config the history stands for.
fn now(history: &History) -> Value {
    history.config(&config()).unwrap()
}

/// A few spellings for each pointer, so that runs often come back to a value, spelled the same or not.
fn pick(path: usize, n: u32) -> Value {
    let values = match path {
        0 | 6 => json!([1, 5, 7, -3]),
        1 => json!([0, 27525, 31457, 65536]),
        2 => json!(["0.5", "0.50", "1.25", "-3"]),
        3 => json!([16, 16.0, 0.1, 2.5]),
        4 => json!([true, false, true, false]),
        _ => json!(["easy", "hard", {"custom": 3}, "hard"]),
    };
    values[n as usize % 4].clone()
}

/// Whether two values from `pick` are one stored value, worked out apart from the crate under test.
fn equal(path: usize, a: &Value, b: &Value) -> bool {
    let number = |v: &Value| match path {
        2 => v.as_str().unwrap().parse::<f64>().unwrap(),
        _ => v.as_f64().unwrap(),
    };
    match path {
        4 | 5 => a == b,
        _ => number(a) == number(b),
    }
}

/// Keeps every whole config.
struct Model {
    configs: Vec<Value>,
    at: usize,
}

impl Model {
    fn now(&self) -> &Value {
        &self.configs[self.at]
    }

    fn push(&mut self, config: Value) {
        self.configs.truncate(self.at + 1);
        self.configs.push(config);
        if self.configs.len() > MAX_HISTORY + 1 {
            self.configs.remove(0);
        }
        self.at = self.configs.len() - 1;
    }
}

/// Every pointer whose value differs between two configs, as edits.
fn changes(old: &Value, new: &Value) -> Vec<Edit> {
    let both = |path: &str| {
        (
            old.pointer(path).unwrap().clone(),
            new.pointer(path).unwrap().clone(),
        )
    };
    let all = PATHS
        .iter()
        .enumerate()
        .map(|(i, path)| (i, path, both(path)));
    all.filter(|(i, _, (old, new))| !equal(*i, old, new))
        .map(|(_, path, (old, new))| edit(path, old, new))
        .collect()
}

#[test]
fn seeded_runs_match_a_model_that_keeps_every_config() {
    let (mut dropped, mut deepest) = (0, 0);
    for seed in 0..4 {
        let mut history = open();
        let mut model = Model {
            configs: vec![config()],
            at: 0,
        };
        let mut saved = config();
        // Long stretches of edits fill the history past its limit, and long stretches of undos empty it.
        for tick in 0..10_000 {
            let roll = |stream| rand(seed, tick, 0, stream);
            let undoing = tick / 700 % 3 == 2;
            let before = model.now().clone();
            let made = match roll(0) % 100 {
                0 => {
                    if before != config() {
                        model.push(config());
                    }
                    history.revert()
                }
                1 => {
                    if before != saved {
                        model.push(saved.clone());
                    }
                    history.discard()
                }
                2 | 3 => {
                    saved = before.clone();
                    history.applied(&saved);
                    Vec::new()
                }
                n if n < if undoing { 70 } else { 15 } => {
                    model.at = model.at.saturating_sub(1);
                    history.undo()
                }
                n if n < if undoing { 80 } else { 28 } => {
                    model.at = (model.at + 1).min(model.configs.len() - 1);
                    history.redo()
                }
                _ => {
                    let path = roll(1) as usize % PATHS.len();
                    let new = pick(path, roll(2));
                    let mut after = before.clone();
                    let old = after.pointer_mut(PATHS[path]).unwrap();
                    if !equal(path, old, &new) {
                        *old = new.clone();
                        model.push(after);
                    } else {
                        dropped += 1;
                    }
                    history.edit(PATHS[path], new).into_iter().collect()
                }
            };
            deepest = deepest.max(model.at);
            assert_eq!(&now(&history), model.now(), "seed {seed}, tick {tick}");
            assert_eq!(history.can_undo(), model.at > 0);
            assert_eq!(history.can_redo(), model.at + 1 < model.configs.len());
            assert_eq!(history.unapplied(), changes(&saved, model.now()));
            assert_eq!(history.since_open(), changes(&config(), model.now()));
            // What a call gives back is exactly the change it made.
            let mut replayed = before;
            for edit in made {
                let value = replayed.pointer_mut(&edit.path).unwrap();
                assert_eq!(*value, edit.old);
                *value = edit.new;
            }
            assert_eq!(&replayed, model.now());
        }
    }
    assert_eq!(deepest, MAX_HISTORY, "the runs reach the limit");
    assert!(dropped > 1000, "the runs end many edits where they began");
}

#[test]
fn an_edit_that_ends_where_it_began_is_dropped_and_keeps_the_redo_tail() {
    let mut history = open();
    let made = history.edit("/speed", json!(9));
    assert_eq!(made, Some(edit("/speed", json!(5), json!(9))));
    history.undo();
    for (path, value) in [
        ("/speed", json!(5)),
        ("/ratio", json!(16)),
        ("/start", json!("0.5")),
        ("/on", json!(true)),
        ("/modes/1", json!("hard")),
    ] {
        assert_eq!(history.edit(path, value), None, "{path}");
    }
    assert_eq!(now(&history), config());
    assert!(!history.can_undo());
    assert_eq!(history.redo(), [edit("/speed", json!(5), json!(9))]);
}

#[test]
fn a_path_no_block_names_is_not_edited() {
    let mut history = open();
    assert_eq!(history.edit("/other", json!("changed")), None);
    assert_eq!(history, open());
}

#[test]
fn a_new_edit_drops_the_redo_tail() {
    let mut history = open();
    history.edit("/speed", json!(6));
    history.edit("/speed", json!(7));
    history.undo();
    history.edit("/on", json!(false));
    assert!(!history.can_redo());
    assert_eq!(history.redo(), []);
    history.undo();
    assert_eq!(now(&history)["speed"], 6);
}

#[test]
fn undo_restores_the_exact_earlier_json() {
    let mut history = open();
    history.edit("/ratio", json!(2.5));
    history.edit("/start", json!("1.25"));
    history.undo();
    history.undo();
    let text = serde_json::to_string(&now(&history)).unwrap();
    assert_eq!(text, serde_json::to_string(&config()).unwrap());
}

#[test]
fn revert_is_one_step_and_outlives_the_dropped_ones() {
    let mut history = open();
    history.edit("/on", json!(false));
    for n in 0..1000 {
        history.edit("/speed", json!(100 + n));
    }
    let edited = now(&history);
    assert_eq!(history.revert().len(), 2);
    assert_eq!(now(&history), config());
    assert_eq!(history.revert(), [], "nothing is left to revert");
    history.undo();
    assert_eq!(now(&history), edited);
    let undone = (0..2000).take_while(|_| !history.undo().is_empty()).count();
    assert_eq!(undone, MAX_HISTORY - 1, "the revert was the 256th step");
    assert_eq!(now(&history)["on"], false, "the first edit was dropped");
    history.revert();
    assert_eq!(now(&history), config());
}

#[test]
fn unapplied_edits_are_the_net_change_since_the_last_write() {
    let mut history = open();
    for (path, value) in [
        ("/speed", json!(6)),
        ("/speed", json!(7)),
        ("/ratio", json!(2.5)),
        ("/ratio", json!(16)),
    ] {
        history.edit(path, value).unwrap();
    }
    assert_eq!(history.unapplied(), [edit("/speed", json!(5), json!(7))]);
    history.applied(&now(&history));
    assert_eq!(history.unapplied(), []);
    assert_eq!(history.since_open(), [edit("/speed", json!(5), json!(7))]);

    // Undoing past a write leaves a change to write.
    history.undo();
    history.undo();
    history.undo();
    assert_eq!(history.unapplied(), [edit("/speed", json!(7), json!(6))]);
    // Going back restores the exact JSON, so the 16.0 that the undo brought back is the applied 16 again.
    let back = [
        edit("/speed", json!(6), json!(7)),
        edit("/ratio", json!(16.0), json!(16)),
    ];
    assert_eq!(history.discard(), back);
    assert_eq!(history.unapplied(), []);
    assert_eq!(now(&history)["speed"], 7, "discard keeps what was applied");
}

#[test]
fn a_config_the_tool_does_not_fit_is_refused() {
    let error = History::new(&tool(), &json!({"speed": "fast"}), &json!({})).unwrap_err();
    assert_eq!((error.block, error.field.as_str()), (Some(0), "number"));
    assert_eq!(open().config(&json!({"speed": 5})), None);
}

#[test]
fn an_edit_is_the_json_the_agent_reads() {
    let made = edit("/jump_speed", json!(27525), json!(31457));
    let json = json!({"path": "/jump_speed", "old": 27525, "new": 31457});
    assert_eq!(serde_json::to_value(&made).unwrap(), json);
    assert_eq!(serde_json::from_value::<Edit>(json).unwrap(), made);
}
