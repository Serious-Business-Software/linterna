use fixed::Fx;
use game::{DrawItem, DrawList, Game};
use physics::{Vec2Fx, WorldPos, rotate, sin_cos};
use playground::scenes::{
    WALK_FLOOR_TOP, WALK_LEDGE_TOP, WALK_RAMP_CENTER_RAW, WALK_RAMP_HALF, WALK_SLOPE_ANGLE,
    WALK_TILE_DRAW_HALF, walker_solid,
};
use playground::{Playground, PlaygroundConfig, Scene};

fn raw(position: WorldPos, axis: usize) -> i32 {
    let position = position.rebase();
    ((i64::from(position.chunk[axis]) << fixed::CHUNK_SHIFT)
        + i64::from(position.local[axis].raw())) as i32
}

fn walker_state() -> playground::PlaygroundState {
    Playground::init(
        &PlaygroundConfig {
            scene: Scene::Walker,
            ..PlaygroundConfig::default()
        },
        5,
    )
    .unwrap()
}

#[test]
fn the_slope_top_ends_exactly_on_the_floor_and_ledge() {
    let center = WorldPos::from_units(Fx(WALK_RAMP_CENTER_RAW.0), Fx(WALK_RAMP_CENTER_RAW.1));
    let (sin, cos) = sin_cos(WALK_SLOPE_ANGLE);
    let high = center.offset(rotate(
        Vec2Fx::new(WALK_RAMP_HALF.neg(), Fx(32_768)),
        sin,
        cos,
    ));
    let low = center.offset(rotate(Vec2Fx::new(WALK_RAMP_HALF, Fx(32_768)), sin, cos));
    assert!(
        (raw(high, 1) - WALK_LEDGE_TOP.raw()).abs() <= 1,
        "slope high end at {}",
        raw(high, 1)
    );
    assert!(
        (raw(low, 1) - WALK_FLOOR_TOP.raw()).abs() <= 1,
        "slope low end at {}",
        raw(low, 1)
    );
}

#[test]
fn every_solid_cell_is_drawn_as_a_smaller_square_with_a_gap() {
    let state = walker_state();
    let mut out = DrawList::default();
    Playground::draw(&state, &mut out);
    let cells = out
        .items()
        .iter()
        .filter(|(_, _, item)| match item {
            DrawItem::Rect { half, .. } => {
                *half == Vec2Fx::new(WALK_TILE_DRAW_HALF, WALK_TILE_DRAW_HALF)
            }
            _ => false,
        })
        .count();
    assert_eq!(cells, walker_solid().len());
    assert!(WALK_TILE_DRAW_HALF.raw() < 32_768);
}

#[test]
fn the_walker_is_a_capsule_with_a_face_and_direction_mark() {
    let state = walker_state();
    let mut out = DrawList::default();
    Playground::draw(&state, &mut out);
    let pieces = out
        .items()
        .iter()
        .filter(|(id, _, _)| (3000..=3005).contains(id))
        .count();
    assert_eq!(pieces, 6, "the walker needs a capsule, eyes, and a mouth");
    let mut moved = state;
    moved.walker_dir = -1;
    let mut mirrored = DrawList::default();
    Playground::draw(&moved, &mut mirrored);
    let eye_x = |list: &DrawList| {
        list.items()
            .iter()
            .find_map(|(id, _, item)| match item {
                DrawItem::Circle { center, .. } if *id == 3003 => Some(raw(*center, 0)),
                _ => None,
            })
            .unwrap()
    };
    assert!(eye_x(&out) != eye_x(&mirrored), "the face does not turn");
}
