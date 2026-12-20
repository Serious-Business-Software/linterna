//! MD-6b, conformance test 7: a replay records its content and refuses to load without exactly that content (mods
//! and runtime content contract, rules 15 and 17).

use game::content::{ContentLibrary, ContentManifest, ContentSet, Limits, Mismatch, Pack};
use game::launch::LaunchContext;
use game::replay::{GAME_REPLAY_CONTENT_VERSION, GameReplay, load_game_replay, verify, verify_in};
use game::session::{Session, SessionError};
use game::{ConfigError, DrawList, Game, Inputs, StateHasher, TickCtx, View, WorldPos};
use serde::Serialize;

/// A game that adds `step.json` from its packs (or 1) to a counter every tick.
struct Stepper;

#[derive(Clone, Serialize)]
struct StepperState {
    value: i64,
}

impl Game for Stepper {
    type Config = i64;
    type State = StepperState;
    const NAME: &'static str = "stepper";
    const TICK_RATE: u32 = 60;

    fn init(config: &i64, _: u32) -> Result<StepperState, ConfigError> {
        Ok(StepperState { value: *config })
    }

    fn tick(state: &mut StepperState, _: &Inputs, ctx: &mut TickCtx) {
        let step = ctx.content().json::<i64>("step.json").ok().flatten();
        state.value += step.unwrap_or(1) + i64::from(ctx.rand(0, 0) % 3);
    }

    fn hash(state: &StepperState, h: &mut StateHasher) {
        h.write_u32(state.value as u32);
    }

    fn draw(_: &StepperState, _: &mut DrawList) {}

    fn view(_: &StepperState) -> View {
        View {
            center: WorldPos::default(),
            half_height: game::Fx::ONE,
        }
    }
}

fn pack(id: &str, step: &str) -> Pack {
    let json =
        format!(r#"{{"format":1,"id":"{id}","version":"1.0.0","game":"stepper","title":"T"}}"#);
    let files = vec![("step.json".to_string(), step.as_bytes().to_vec())];
    Pack::from_files(id, json.as_bytes(), files, &Limits::DEFAULT).unwrap()
}

fn recorded(packs: Vec<Pack>, launch: Option<LaunchContext>) -> GameReplay {
    let set = ContentSet::new("stepper", packs, &Limits::DEFAULT).unwrap();
    let mut s = Session::<Stepper>::with_content(0, 4, launch, set, 32).unwrap();
    for _ in 0..90 {
        s.step(&Inputs::default());
    }
    s.record()
}

fn library(packs: &[Pack]) -> ContentLibrary {
    let mut library = ContentLibrary::new();
    for p in packs {
        library.add(p.clone());
    }
    library
}

#[test]
fn a_replay_with_content_is_version_3_and_verifies_with_its_library() {
    let packs = vec![pack("base", "2"), pack("hard", "5")];
    let replay = recorded(packs.clone(), None);
    assert_eq!(replay.version, GAME_REPLAY_CONTENT_VERSION);
    let manifest = replay.content.as_ref().unwrap();
    let ids: Vec<_> = manifest.packs.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids, ["base", "hard"]);
    let back = load_game_replay(&serde_json::to_string(&replay).unwrap()).unwrap();
    assert_eq!(back, replay);
    assert_eq!(
        verify_in::<Stepper>(&replay, &library(&packs)).unwrap(),
        None
    );
    let session = Session::<Stepper>::from_replay_in(&replay, &library(&packs), 32).unwrap();
    assert_eq!(session.content().manifest(), *manifest);
    let launched = recorded(packs.clone(), Some(LaunchContext::default()));
    assert_eq!(launched.version, GAME_REPLAY_CONTENT_VERSION);
    assert!(launched.launch.is_some());
    assert_eq!(
        verify_in::<Stepper>(&launched, &library(&packs)).unwrap(),
        None
    );
}

#[test]
fn a_replay_with_content_refuses_without_it() {
    let packs = vec![pack("base", "2"), pack("hard", "5")];
    let replay = recorded(packs.clone(), None);
    let err = Session::<Stepper>::from_replay(&replay, 32).err().unwrap();
    assert!(matches!(&err, SessionError::Content(Mismatch::Missing { id, .. }) if id == "base"));
    let text = err.to_string();
    assert!(
        text.starts_with("the replay needs content that is not loaded: pack base 1.0.0 (sha256 "),
        "{text}"
    );
    assert!(matches!(
        verify::<Stepper>(&replay),
        Err(SessionError::Content(_))
    ));

    let missing = Session::<Stepper>::from_replay_in(&replay, &library(&packs[..1]), 32)
        .err()
        .unwrap();
    assert!(
        matches!(&missing, SessionError::Content(Mismatch::Missing { id, .. }) if id == "hard")
    );
    let changed = library(&[pack("base", "2"), pack("hard", "6")]);
    let err = Session::<Stepper>::from_replay_in(&replay, &changed, 32)
        .err()
        .unwrap();
    assert!(matches!(&err, SessionError::Content(Mismatch::Changed { id, .. }) if id == "hard"));
    assert!(
        err.to_string().contains("was recorded with sha256"),
        "{err}"
    );
}

#[test]
fn content_and_version_must_agree() {
    let packs = vec![pack("base", "2")];
    let lib = library(&packs);
    let replay = recorded(packs, None);
    let mut without = replay.clone();
    without.content = None;
    assert!(matches!(
        Session::<Stepper>::from_replay_in(&without, &lib, 32),
        Err(SessionError::Version(3))
    ));
    let mut empty = replay.clone();
    empty.content = Some(ContentManifest::default());
    assert!(matches!(
        Session::<Stepper>::from_replay_in(&empty, &lib, 32),
        Err(SessionError::Version(3))
    ));
    let mut old = replay.clone();
    old.version = 1;
    assert!(matches!(
        Session::<Stepper>::from_replay_in(&old, &lib, 32),
        Err(SessionError::Version(1))
    ));
    let plain = Session::<Stepper>::new(0, 4, 32).unwrap().record();
    assert!(Session::<Stepper>::from_replay_in(&plain, &ContentLibrary::new(), 32).is_ok());
}
