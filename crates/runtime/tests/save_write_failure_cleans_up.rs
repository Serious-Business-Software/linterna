//! A save that cannot replace its slot reports the error and leaves no temporary file behind.

use game::SaveSlot;
use runtime::saves::SaveSlots;
use std::path::PathBuf;

struct Scratch(PathBuf);

fn slot() -> SaveSlot {
    SaveSlot {
        game: "test".into(),
        seed: 7,
        config: serde_json::json!({}),
        inputs: Vec::new(),
        tick: 0,
        hash: "0".into(),
        content: None,
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_failed_rename_removes_the_temporary_file() {
    let root = std::env::temp_dir().join(format!("linterna-save-failure-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir(&root).unwrap();
    let scratch = Scratch(root);
    let saves = scratch.0.join("saves");
    // A folder where the slot's file should be makes the final rename fail.
    std::fs::create_dir_all(saves.join("blocked.json").join("inner")).unwrap();
    let slots = SaveSlots::next_to_config(Some(&scratch.0.join("game.json")));

    let err = slots
        .write("blocked", &slot())
        .expect_err("a folder in the way refuses the save");
    assert!(format!("{err:#}").contains("writing save"), "{err:#}");

    let names: Vec<String> = std::fs::read_dir(&saves)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["blocked.json".to_string()]);

    slots.write("open", &slot()).unwrap();
    assert_eq!(slots.read("open").unwrap(), Some(slot()));
}
