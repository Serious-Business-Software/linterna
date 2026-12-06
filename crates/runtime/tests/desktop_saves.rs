use game::session::Session;
use game::{Inputs, Shell, ShellPhase, buttons};
use pong::{Pong, PongConfig};
use runtime::saves::SaveSlots;
use std::path::PathBuf;

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("linterna-shell-{name}-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        Self(root)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn named_slots_round_trip_beside_the_supplied_config() {
    let scratch = Scratch::new("round-trip");
    let slots = SaveSlots::next_to_config(Some(&scratch.0.join("pong.json")));
    assert!(slots.read("first").unwrap().is_none());

    let mut session = Session::<Shell<Pong>>::new(PongConfig::default(), 3, 10).unwrap();
    slots.write("first", &session.state().save()).unwrap();
    let mut start = Inputs::default();
    start.players[0].buttons = buttons::START;
    session.step(&start);
    let saved = session.state().save();
    slots.write("first", &saved).unwrap();

    assert!(scratch.0.join("saves/first.json").is_file());
    assert_eq!(
        std::fs::read_dir(scratch.0.join("saves")).unwrap().count(),
        1
    );
    let loaded = slots.read("first").unwrap().unwrap();
    assert_eq!(loaded, saved);
    assert_eq!(
        Shell::<Pong>::load(loaded).unwrap().phase(),
        ShellPhase::Playing
    );
}

#[test]
fn slot_paths_stay_in_saves_and_bad_json_is_reported() {
    let scratch = Scratch::new("invalid");
    let slots = SaveSlots::next_to_config(Some(&scratch.0.join("pong.json")));
    assert!(slots.read("../outside").is_err());
    assert!(slots.read("").is_err());
    std::fs::create_dir(scratch.0.join("saves")).unwrap();
    std::fs::write(scratch.0.join("saves/broken.json"), "{").unwrap();
    assert!(slots.read("broken").is_err());
}
