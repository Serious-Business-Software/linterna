mod toy;

use fixed::{Fx, Vec2Fx, WorldPos};
use game::{
    Color, DrawItem, DrawList, Event, Game, Inputs, PlayerInput, StateHasher, TickCtx, buttons,
};
use toy::{Toy, ToyConfig};

#[test]
fn init_then_three_action_ticks_counts_three() {
    let mut s = Toy::init(&ToyConfig { start: 2 }, 1).unwrap();
    let mut inputs = Inputs::default();
    inputs.players[0] = PlayerInput {
        axis: [0, 0],
        buttons: buttons::ACTION,
    };
    for t in 0..3 {
        let mut ctx = TickCtx::new(1, t);
        Toy::tick(&mut s, &inputs, &mut ctx);
        assert_eq!(
            ctx.events(),
            &[Event {
                kind: "press",
                id: 1,
                value: t as i32
            }]
        );
    }
    // The toy adds 1000 on odd random draws, so only the low part counts the presses.
    assert_eq!(s.counter % 1000, 3);
    assert_eq!(s.pos, WorldPos::from_units(Fx::from_int(2), Fx::ZERO));
}

#[test]
fn a_bad_config_is_a_structured_error() {
    let e = Toy::init(&ToyConfig { start: -1 }, 1).err().unwrap();
    assert_eq!(e.to_string(), "start: must not be negative");
}

#[test]
fn ctx_rand_matches_the_fixed_rand() {
    let ctx = TickCtx::new(1, 2);
    assert_eq!(ctx.tick(), 2);
    assert_eq!(ctx.rand(5, 7), fixed::rand(1, 2, 7, 5));
}

#[test]
fn emit_collects_events_in_order() {
    let mut ctx = TickCtx::new(0, 0);
    ctx.emit("a", 1, -1);
    ctx.emit("b", 2, 0);
    ctx.emit("a", 3, 9);
    let seen: Vec<_> = ctx
        .events()
        .iter()
        .map(|e| (e.kind, e.id, e.value))
        .collect();
    assert_eq!(seen, [("a", 1, -1), ("b", 2, 0), ("a", 3, 9)]);
}

#[test]
fn the_hasher_depends_on_field_order() {
    let hash = |a: u32, b: u32| {
        let mut h = StateHasher::new();
        h.write_u32(a);
        h.write_u32(b);
        h.finish()
    };
    assert_eq!(hash(1, 2), hash(1, 2));
    assert_ne!(hash(1, 2), hash(2, 1));
    let mut h = StateHasher::new();
    h.write_i32(-1);
    h.write_fx(Fx::ONE);
    h.write_pos(WorldPos::from_units(Fx::ONE, Fx::ONE));
    assert_ne!(h.finish(), StateHasher::new().finish());
}

#[test]
fn the_draw_list_round_trips_and_clears() {
    let mut list = DrawList::default();
    let item = DrawItem::Rect {
        center: WorldPos::default(),
        half: Vec2Fx::ZERO,
        color: Color::Red,
    };
    list.push(4, true, item.clone());
    list.push(
        5,
        false,
        DrawItem::Number {
            pos: WorldPos::default(),
            value: 7,
            digit_height: Fx::ONE,
            color: Color::Clear,
        },
    );
    assert_eq!(list.items().len(), 2);
    assert_eq!(list.items()[0], (4, true, item));
    list.clear();
    assert!(list.items().is_empty());
}

#[test]
fn world_pos_serde_round_trips_as_raw_chunk_and_local() {
    let s = Toy::init(&ToyConfig { start: 2 }, 1).unwrap();
    let j = serde_json::to_value(&s).unwrap();
    assert_eq!(
        j["pos"],
        serde_json::json!({"chunk": [0, 0], "local": [131072, 0]})
    );
}

#[test]
fn serde_pos_rebases_when_deserializing() {
    #[derive(serde::Deserialize)]
    struct W(#[serde(with = "game::serde_pos")] WorldPos);
    let big = 1024 * 65536 + 5;
    let w: W =
        serde_json::from_value(serde_json::json!({"chunk": [0, 0], "local": [big, -1]})).unwrap();
    assert_eq!(w.0.chunk, [1, -1]);
    assert_eq!(w.0.local[0].0, 5);
    assert_eq!(w.0.local[1].0, (1 << 26) - 1);
}

#[test]
fn input_axes_clamp_to_one() {
    let mut i = Inputs::default();
    i.players[1].axis = [100, -100];
    i.players[1].buttons = buttons::START;
    let c = i.clamped();
    assert_eq!(c.players[1].axis, [1, -1]);
    assert_eq!(c.players[1].buttons, buttons::START);
}
