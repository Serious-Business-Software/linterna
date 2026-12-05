//! Drop and bounce keep a short trail of each ball's recent positions in the state, hash it, and draw it.

use game::{DrawItem, DrawList, Game, Inputs, StateHasher, TickCtx};
use playground::{Playground, PlaygroundConfig, PlaygroundState, Scene, TRAIL_LEN};

fn run(scene: Scene, ticks: u32) -> PlaygroundState {
    let config = PlaygroundConfig {
        scene,
        ..PlaygroundConfig::default()
    };
    let mut state = Playground::init(&config, 3).unwrap();
    for tick in 0..ticks {
        let mut ctx = TickCtx::new(3, tick);
        Playground::tick(&mut state, &Inputs::default(), &mut ctx);
    }
    state
}

fn hash(state: &PlaygroundState) -> fixed::StateHash {
    let mut h = StateHasher::new();
    Playground::hash(state, &mut h);
    h.finish()
}

fn circles(state: &PlaygroundState) -> usize {
    let mut out = DrawList::default();
    Playground::draw(state, &mut out);
    out.items()
        .iter()
        .filter(|(_, _, item)| matches!(item, DrawItem::Circle { .. }))
        .count()
}

#[test]
fn trails_fill_up_to_their_cap_and_no_further() {
    let short = run(Scene::Drop, 10);
    assert_eq!(short.trails[0].len(), 5);
    let long = run(Scene::Bounce, 300);
    for trail in &long.trails {
        assert_eq!(trail.len(), TRAIL_LEN);
    }
}

#[test]
fn the_trail_is_part_of_the_hash() {
    let state = run(Scene::Drop, 40);
    let mut changed = state.clone();
    changed.trails[0].remove(0);
    assert_ne!(hash(&state), hash(&changed));
}

#[test]
fn trails_are_drawn_behind_the_balls() {
    let state = run(Scene::Bounce, 60);
    assert!(circles(&state) > 5 + 5 * 10, "{} circles", circles(&state));
}

#[test]
fn scenes_without_balls_to_trail_keep_no_trail() {
    let state = run(Scene::Slide, 60);
    assert!(state.trails.iter().all(Vec::is_empty));
}
