//! Skeletal animation contract tests 21 (the replay-query and save half), 23 and 24 on `skel::conformance::Puppet`:
//! its state JSON carries `bones` that replay queries read, its saves load where only `SaveGame::prepare` registers
//! the skeleton, it passes the netplay sync test, and every fixture's pose matches the committed goldens. Only the
//! save test calls `prepare` in this binary, so it can check that nothing registered the skeleton before.

use game::query::{Condition, first_tick};
use game::save::SaveFile;
use game::session::Session;
use game::{Inputs, PlayerInput};
use netplay::{InputScript, sync_test};
use skel::conformance::{HURT, Puppet, PuppetState, chain, goldens, ik_arm, layered, weighted};
use skel::{SkeletonData, SkeletonId};

/// A conformance fixture's constructor.
type Fixture = fn() -> SkeletonData;

fn press(buttons: u16) -> Inputs {
    let mut inputs = Inputs::default();
    inputs.players[0] = PlayerInput {
        axis: [0, 0],
        buttons,
    };
    inputs
}

fn foot_y(session: &Session<Puppet>) -> i64 {
    let state = session.state_json().expect("state JSON");
    state["hero"]["bones"]["foot_l"]["y"]
        .as_i64()
        .expect("an integer")
}

#[test]
fn replay_queries_read_bones() {
    let mut session = Session::<Puppet>::new((), 3, 16).expect("a session");
    let mut ys = vec![foot_y(&session)];
    for _ in 0..90 {
        session.step(&Inputs::default());
        ys.push(foot_y(&session));
    }
    let ground = *ys.iter().min().expect("ticks");
    assert!(ys[0] > ground, "the foot starts off the ground");
    let first = ys.iter().position(|y| *y <= ground).expect("reached") as u32;
    let condition = Condition::parse(&format!("/hero/bones/foot_l/y <= {ground}")).expect("parses");
    let found = first_tick::<Puppet>(&session.record(), &condition).expect("runs");
    assert_eq!(found, Some(first));
}

#[test]
fn saves_load_where_only_prepare_registers() {
    let mut session = Session::<Puppet>::new((), 5, 64).expect("a session");
    for _ in 0..20 {
        session.step(&Inputs::default());
    }
    session.step(&press(HURT));
    session.step(&press(0));
    let json = session.state_json().expect("state JSON");
    assert!(
        serde_json::from_value::<PuppetState>(json.clone()).is_err(),
        "nothing has registered the skeleton yet"
    );
    assert!(json["hero"]["tracks"][0]["previous"].is_object(), "mid-mix");
    let text = SaveFile::of(&session, 0).expect("saves").to_json();
    let file = SaveFile::from_json(&text).expect("a save file");
    let loaded: Session<Puppet> = file.into_session(64).expect("loads");
    assert_eq!(loaded.state(), session.state());
    assert_eq!(loaded.hash(), session.hash());
}

#[test]
fn puppet_passes_the_sync_test() {
    for depth in [1, 2, 8] {
        let script = InputScript::new(0x5eed_0000 + u64::from(depth));
        if let Err(e) = sync_test::<Puppet>(serde_json::Value::Null, 9, 180, depth, &script) {
            panic!("depth {depth}: {e}");
        }
    }
}

#[test]
fn pose_goldens() {
    let fixtures: [(&str, Fixture); 4] = [
        ("chain", chain),
        ("weighted", weighted),
        ("ik_arm", ik_arm),
        ("layered", layered),
    ];
    let mut wrong = Vec::new();
    for (name, fixture) in fixtures {
        let got = goldens::run(SkeletonId::leak(fixture()));
        if goldens::expected(name).as_ref() != Some(&got) {
            wrong.push(format!(
                "\"{name}\": {}",
                serde_json::to_string(&got).expect("json")
            ));
        }
    }
    assert!(wrong.is_empty(), "goldens differ:\n{}", wrong.join(",\n"));
}
