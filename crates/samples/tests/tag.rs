//! Tag, the render plan sample: a touch passes "it" on and flashes the tagged player through the `flash` material;
//! the plan holds a camera per player in its half of the screen, a minimap target of dots and a CRT finish; and
//! the shader passes the engine's checks and draws.

use linterna::game::render::{PostPass, TargetContent};
use linterna::prelude::*;
use linterna::screenshot::Screenshots;
use samples::tag::{FLASH, MINIMAP, MINIMAP_SIZE, Tag, TagConfig};

fn session() -> Session<Tag> {
    Session::<Tag>::new(TagConfig::default(), 1, 60).unwrap()
}

/// Player one walks right into player two, who stands still, until the tag.
fn tagged(session: &mut Session<Tag>) {
    let mut inputs = Inputs::default();
    inputs.players[0].axis = [1, 0];
    for _ in 0..200 {
        session.step(&inputs);
        if session.state().tags > 0 {
            return;
        }
    }
    panic!("no tag in 200 ticks: {:?}", session.state());
}

#[test]
fn a_touch_passes_it_on_and_flashes_the_tagged_player() {
    let mut session = session();
    assert_eq!(session.state().it, 0);
    tagged(&mut session);
    let state = session.state();
    assert_eq!(state.it, 1, "player two is it now");
    assert_eq!(state.players[1].flash, 30);
    assert_eq!(state.players[0].flash, 0);
    assert_eq!(state.wait, 45);

    let mut list = DrawList::default();
    Tag::draw(state, &mut list);
    let flashing: Vec<(u32, MaterialUse)> = (0..list.items().len())
        .filter_map(|i| list.material(i).map(|m| (list.items()[i].0, m)))
        .collect();
    assert_eq!(flashing.len(), 1, "{flashing:?}");
    assert_eq!(flashing[0].0, 2, "player two's sprite flashes");
    assert_eq!(flashing[0].1.material, FLASH);
    assert_eq!(
        flashing[0].1.params[0],
        Fx::ONE,
        "full strength on the tick of the hit"
    );

    // The new chaser waits, so standing still it cannot tag back; the flash fades out.
    let before = state.players[1].pos;
    for _ in 0..30 {
        session.step(&Inputs::default());
    }
    let state = session.state();
    assert_eq!(state.tags, 1);
    assert_eq!(state.players[1].pos, before);
    let mut list = DrawList::default();
    Tag::draw(state, &mut list);
    assert!((0..list.items().len()).all(|i| list.material(i).is_none()));
}

#[test]
fn the_plan_splits_the_screen_and_draws_a_minimap_and_a_crt() {
    let mut session = session();
    let mut inputs = Inputs::default();
    inputs.players[1].axis = [0, -1];
    for _ in 0..16 {
        session.step(&inputs);
    }
    let state = session.state();
    let mut plan = RenderPlan::default();
    Tag::render(state, &mut plan);
    let cameras = plan.cameras();
    assert_eq!(cameras.len(), 2);
    for (n, viewport) in [Viewport::LEFT_HALF, Viewport::RIGHT_HALF]
        .into_iter()
        .enumerate()
    {
        assert_eq!(cameras[n].0, CameraId(n as u8));
        assert_eq!(cameras[n].1.viewport, viewport);
        assert_eq!(
            cameras[n].1.view.center, state.players[n].pos,
            "camera {n} follows its player"
        );
    }
    let [(id, desc, dots)] = plan.targets() else {
        panic!("one target: {:?}", plan.targets())
    };
    assert_eq!(
        (*id, desc.size, desc.content),
        (MINIMAP, MINIMAP_SIZE, TargetContent::List)
    );
    assert_eq!(
        desc.view,
        Tag::view(state),
        "the minimap shows the whole arena"
    );
    assert_eq!(dots.items().len(), 2, "a dot per player");
    let finish = plan.passes(PostStage::Final);
    assert!(matches!(finish, [PostPass::Crt { .. }]), "{finish:?}");
    assert!(plan.passes(PostStage::World).is_empty());
}

#[test]
fn the_flash_shader_draws_with_no_fallback() {
    let mut session = session();
    tagged(&mut session);
    let mut shots = Screenshots::for_game::<Tag>(None).expect("a GPU");
    let (flashing, described) = shots.described(&session, [320, 180]).unwrap();
    let described = described.expect("the plan is not the default");
    assert!(
        described.starts_with("plan: cameras 0, 1; targets 0 96x64; final: crt"),
        "{described}"
    );
    assert!(
        !described.contains("fallback") && !described.contains("warning"),
        "{described}"
    );

    // The same state without the flash draws player two's sprite darker: the material whitened it.
    let mut calm = session.clone();
    calm.with_state(|state| state.players[1].flash = 0);
    let (plain, _) = shots.described(&calm, [320, 180]).unwrap();
    let sum = |image: &linterna::screenshot::RgbaImage| -> u64 {
        // Player two is centred in the right half's camera.
        let mut total = 0;
        for y in 85..95 {
            for x in 235..245 {
                let p = image.pixel(x, y);
                total += u64::from(p[0]) + u64::from(p[1]) + u64::from(p[2]);
            }
        }
        total
    };
    assert!(
        sum(&flashing) > sum(&plain) + 3000,
        "{} against {}",
        sum(&flashing),
        sum(&plain)
    );
}
