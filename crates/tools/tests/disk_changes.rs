//! Conformance test 4 of the on-demand tools contract, changes on disk while a tool is open (rule 12), and Apply's text.

use fixed::rand;
use serde_json::{Value, json};
use tools::{ApplyError, Conflict, Edit, History, SpliceError, Tool};

/// The game's defaults, which complete what a file leaves out.
fn defaults() -> Value {
    json!({"speed": 16, "jump": 5, "start": "1", "on": false, "other": 0})
}

fn tool() -> Tool {
    Tool::from_value(json!({"title": "T", "game": "g", "blocks": [
        {"number": "/speed", "as": "float"},
        {"number": "/jump", "as": "int"},
        {"number": "/start", "as": "fx_text"},
        {"toggle": "/on"}
    ]}))
    .unwrap()
}

/// The config file and a game that reads 16.0 as 16.
struct Disk(String);

impl Disk {
    fn file(&self) -> Value {
        serde_json::from_str(&self.0).unwrap()
    }

    fn completed(&self) -> Value {
        let mut config = defaults();
        for (key, value) in self.file().as_object().unwrap() {
            config[key] = match value.as_f64() {
                Some(n) if n.fract() == 0.0 => json!(n as i64),
                _ => value.clone(),
            };
        }
        config
    }

    fn open(&self) -> History {
        History::new(&tool(), &self.completed(), &self.file()).unwrap()
    }

    fn read(&self, history: &mut History) -> Vec<Edit> {
        history.read(&self.file(), &self.completed()).unwrap()
    }

    fn live(&self, history: &History) -> Value {
        history.config(&self.completed()).unwrap()
    }

    fn apply(&mut self, history: &mut History) -> Result<(), ApplyError> {
        self.0 = history.apply_to(&self.0, &self.live(history))?;
        history.applied(&self.file());
        Ok(())
    }
}

fn disk(text: &str) -> Disk {
    Disk(text.into())
}

fn edit(path: &str, old: Value, new: Value) -> Edit {
    Edit {
        path: path.into(),
        old,
        new,
    }
}

fn conflict(path: &str, mine: Value, theirs: Value) -> Conflict {
    Conflict {
        path: path.into(),
        mine,
        theirs,
    }
}

const FILE: &str =
    "{\n  \"speed\": 16.0,\n  \"jump\": 5,\n  \"start\": \"1.0\",\n  \"other\": 1\n}\n";

#[test]
fn a_file_saying_16_0_for_a_live_16_is_no_conflict() {
    let mut disk = disk(FILE);
    let mut history = disk.open();
    history.edit("/speed", json!(20)).unwrap();
    // Read again as it was, then with a change elsewhere and the same numbers spelled another way.
    assert_eq!(disk.read(&mut history), []);
    assert_eq!(history.conflicts(), []);
    disk.0 = FILE
        .replace("16.0", "16")
        .replace("\"1.0\"", "\"1\"")
        .replace("5", "7");
    let taken = disk.read(&mut history);
    assert_eq!(taken, [edit("/jump", json!(5), json!(7))]);
    assert_eq!(history.conflicts(), []);
    assert_eq!(history.unapplied(), [edit("/speed", json!(16), json!(20))]);
    disk.apply(&mut history).unwrap();
    let expected = FILE.replace("16.0", "20").replace("5", "7");
    assert_eq!(disk.0, expected.replace("\"1.0\"", "\"1\""));
}

#[test]
fn reading_back_what_apply_wrote_changes_nothing() {
    let mut disk = disk(FILE);
    let mut history = disk.open();
    history.edit("/jump", json!(9)).unwrap();
    history.edit("/on", json!(true)).unwrap();
    disk.apply(&mut history).unwrap();
    let expected = FILE
        .replace("5", "9")
        .replace(": 1\n", ": 1,\n  \"on\": true\n");
    assert_eq!(disk.0, expected);
    let before = history.clone();
    assert_eq!(disk.read(&mut history), []);
    assert_eq!(history, before);
    // Nothing to write leaves the text as it is.
    disk.apply(&mut history).unwrap();
    assert_eq!(disk.0, expected);
}

#[test]
fn a_change_without_an_unapplied_edit_there_is_taken_in_as_one_step() {
    let mut disk = disk(FILE);
    let mut history = disk.open();
    history.edit("/jump", json!(9)).unwrap();
    disk.0 = r#"{"speed": 3, "jump": 5, "on": true, "other": 8}"#.into();
    let taken = disk.read(&mut history);
    // The file no longer gives `start`, so the game's default counts, which is the value it had.
    let expected = [
        edit("/speed", json!(16), json!(3)),
        edit("/on", json!(false), json!(true)),
    ];
    assert_eq!(taken, expected);
    let live = json!({"speed": 3, "jump": 9, "start": "1.0", "on": true, "other": 8});
    assert_eq!(disk.live(&history), live);
    assert_eq!(history.unapplied(), [edit("/jump", json!(5), json!(9))]);
    history.undo();
    assert_eq!(disk.live(&history)["speed"], 16);
    history.undo();
    assert_eq!(disk.live(&history)["jump"], 5);
}

/// A tool with an unapplied edit of `/jump` from 5 to 9, and a file that then says 7.
fn in_conflict() -> (Disk, History) {
    let mut disk = disk(FILE);
    let mut history = disk.open();
    history.edit("/jump", json!(9)).unwrap();
    disk.0 = FILE.replace("5", "7");
    assert_eq!(disk.read(&mut history), []);
    let conflicts = [conflict("/jump", json!(9), json!(7))];
    assert_eq!(history.conflicts(), conflicts);
    (disk, history)
}

#[test]
fn apply_writes_nothing_until_a_conflict_is_answered() {
    let (mut disk, mut history) = in_conflict();
    let refused = disk.apply(&mut history);
    assert_eq!(refused, Err(ApplyError::Conflict("/jump".into())));
    assert_eq!(disk.0, FILE.replace("5", "7"));
    // Reading the same file again still asks.
    assert_eq!(disk.read(&mut history), []);
    assert_eq!(history.conflicts().len(), 1);
}

#[test]
fn keep_mine_writes_mine_over_theirs() {
    let (mut disk, mut history) = in_conflict();
    history.keep_mine("/jump");
    assert_eq!(history.conflicts(), []);
    assert_eq!(history.unapplied(), [edit("/jump", json!(7), json!(9))]);
    // Their value is the baseline now, so the same file asks nothing more, and another change does.
    assert_eq!(disk.read(&mut history), []);
    assert_eq!(history.conflicts(), []);
    let mut other = history.clone();
    Disk(FILE.replace("5", "8")).read(&mut other);
    assert_eq!(other.conflicts(), [conflict("/jump", json!(9), json!(8))]);
    disk.apply(&mut history).unwrap();
    assert_eq!(disk.0, FILE.replace("5", "9"));
    assert_eq!(history.unapplied(), []);
}

#[test]
fn take_theirs_gives_the_game_their_value() {
    let (mut disk, mut history) = in_conflict();
    let taken = history.take_theirs("/jump");
    assert_eq!(taken, [edit("/jump", json!(9), json!(7))]);
    assert_eq!(history.conflicts(), []);
    assert_eq!(history.unapplied(), []);
    disk.apply(&mut history).unwrap();
    assert_eq!(disk.0, FILE.replace("5", "7"));
    // It is a step, so mine can still be had back.
    history.undo();
    assert_eq!(history.unapplied(), [edit("/jump", json!(7), json!(9))]);
}

#[test]
fn an_answer_where_nothing_conflicts_does_nothing() {
    let (_, mut history) = in_conflict();
    let before = history.clone();
    history.keep_mine("/speed");
    assert_eq!(history.take_theirs("/speed"), []);
    assert_eq!(history, before);
}

#[test]
fn discard_in_a_conflict_goes_to_what_the_file_says() {
    let (disk, mut history) = in_conflict();
    assert_eq!(history.discard(), [edit("/jump", json!(9), json!(7))]);
    assert_eq!(history.conflicts(), []);
    assert_eq!(disk.live(&history), disk.completed());
}

#[test]
fn a_conflict_ends_when_the_file_goes_back_or_comes_to_mine() {
    for text in [FILE.to_string(), FILE.replace("5", "9")] {
        let (_, mut history) = in_conflict();
        let disk = Disk(text);
        assert_eq!(disk.read(&mut history), []);
        assert_eq!(history.conflicts(), []);
        let unapplied = history.unapplied().len();
        assert_eq!(unapplied, usize::from(disk.0 == FILE));
        assert_eq!(disk.live(&history)["jump"], 9);
    }
}

#[test]
fn a_key_the_file_drops_or_gains_is_a_change() {
    let mut without = disk(r#"{"speed": 16}"#);
    let mut history = without.open();
    history.edit("/jump", json!(9)).unwrap();
    without.0 = r#"{"speed": 16, "jump": 6}"#.into();
    without.read(&mut history);
    assert_eq!(history.conflicts(), [conflict("/jump", json!(9), json!(6))]);
    history.keep_mine("/jump");
    // Without the key the game reads its default.
    without.0 = r#"{"speed": 16}"#.into();
    without.read(&mut history);
    assert_eq!(history.conflicts(), [conflict("/jump", json!(9), json!(5))]);
    history.keep_mine("/jump");
    without.apply(&mut history).unwrap();
    assert_eq!(without.0, r#"{"speed": 16, "jump": 9}"#);
}

#[test]
fn a_change_not_yet_read_is_not_written_over() {
    let mut disk = disk(FILE);
    let mut history = disk.open();
    history.edit("/jump", json!(9)).unwrap();
    for (from, to, path) in [("5", "7", "/jump"), ("16.0", "17", "/speed")] {
        disk.0 = FILE.replace(from, to);
        let refused = disk.apply(&mut history);
        assert_eq!(refused, Err(ApplyError::Changed(path.into())));
    }
    disk.0 = "{".into();
    let refused = history.apply_to("{", &defaults());
    assert!(matches!(
        refused,
        Err(ApplyError::Splice(SpliceError::NotJson(_)))
    ));
}

#[test]
fn a_config_the_tool_no_longer_fits_leaves_everything_as_it_was() {
    let (_, mut history) = in_conflict();
    let before = history.clone();
    let config = json!({"speed": 1, "jump": "high", "start": "1", "on": true});
    let error = history.read(&config, &config).unwrap_err();
    assert_eq!((error.block, error.field.as_str()), (Some(1), "number"));
    assert_eq!(history, before);
}

/// Edits, writes, disk changes and answers in any order. A simple model tracks one pointer's value in the file and live.
#[test]
fn seeded_runs_never_lose_a_change() {
    let (mut asked, mut wrote) = (0, 0);
    for seed in 0..200 {
        let mut disk = disk(FILE);
        let mut history = disk.open();
        for tick in 0..100 {
            let roll = |stream, below| rand(seed, tick, 0, stream) % below;
            let value = json!(roll(1, 4) + 5);
            let live = disk.live(&history)["jump"].clone();
            let base = history.clone();
            match roll(0, 6) {
                0 | 1 => drop(history.edit("/jump", value)),
                2 => {
                    let mut file = disk.file();
                    file["jump"] = value.clone();
                    disk.0 = file.to_string();
                    disk.read(&mut history);
                    let now = disk.live(&history)["jump"].clone();
                    match history.conflicts().is_empty() {
                        // Taken in, or the file did not change and the edit stays.
                        true => assert!(now == value || now == live),
                        false => {
                            asked += 1;
                            assert_eq!(history.conflicts(), [conflict("/jump", live, value)]);
                        }
                    }
                }
                3 => history.keep_mine("/jump"),
                4 => drop(history.take_theirs("/jump")),
                _ => {
                    let before = disk.0.clone();
                    match disk.apply(&mut history) {
                        Ok(()) => {
                            wrote += 1;
                            assert_eq!(disk.completed(), disk.live(&history));
                        }
                        Err(error) => {
                            assert_eq!(error, ApplyError::Conflict("/jump".into()));
                            assert_eq!((&disk.0, &history), (&before, &base));
                        }
                    }
                }
            }
            // With nothing asked and nothing unapplied, the game has what the file says.
            if history.conflicts().is_empty() && history.unapplied().is_empty() {
                assert_eq!(disk.live(&history), disk.completed());
            }
        }
    }
    assert!(asked > 500 && wrote > 500, "{asked} asked, {wrote} written");
}
