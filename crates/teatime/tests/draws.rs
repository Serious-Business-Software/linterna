//! What Teatime draws: each room's background, Ivy, Bram and the kettle's steam in the kitchen, and the biscuit tin
//! on the parlour's shelf.

use linterna::prelude::*;
use teatime::sprites::{BRAM, IVY, KITCHEN, PARLOUR, STEAM, TIN};
use teatime::{Room, Teatime, TeatimeConfig};

fn sprites(state: &teatime::TeatimeState) -> Vec<SpriteId> {
    let mut list = DrawList::default();
    <Teatime as Game>::draw(state, &mut list);
    list.items()
        .iter()
        .filter_map(|(_, _, item)| match item {
            DrawItem::Sprite { sprite, .. } => Some(*sprite),
            _ => None,
        })
        .collect()
}

#[test]
fn the_kitchen_has_its_people_and_the_steam_once_the_kettle_sings() {
    let mut state = Teatime::init(&TeatimeConfig::default(), 1).unwrap();
    let drawn = sprites(&state);
    assert_eq!(drawn[0], KITCHEN, "the room is drawn first");
    assert!(drawn.contains(&IVY) && drawn.contains(&BRAM));
    assert!(!drawn.contains(&STEAM), "no steam before the kettle sings");
    state.kettle_on = true;
    assert!(sprites(&state).contains(&STEAM));
}

#[test]
fn the_parlour_has_the_tin_until_ivy_takes_it() {
    let mut state = Teatime::init(&TeatimeConfig::default(), 1).unwrap();
    state.room = Room::Parlour;
    let drawn = sprites(&state);
    assert_eq!(drawn[0], PARLOUR);
    assert!(drawn.contains(&TIN) && drawn.contains(&IVY));
    assert!(!drawn.contains(&BRAM), "Bram stays in the kitchen");
    state.has_tin = true;
    assert!(!sprites(&state).contains(&TIN));
}

#[test]
fn the_view_is_the_whole_room() {
    let state = Teatime::init(&TeatimeConfig::default(), 1).unwrap();
    let view = <Teatime as Game>::view(&state);
    assert_eq!(view.half_height, Fx::from_int(45));
    assert_eq!(view.center, WorldPos::from_units(Fx::ZERO, Fx::ZERO));
}
