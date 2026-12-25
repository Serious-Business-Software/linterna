//! What a runner draws over the game changes nothing of the game's own frame: every item stays where it was, with its
//! clip, material, blend mode and flash (on-demand tools contract, rule 22).

mod tool_panel_rig;

use fixed::{Fx, Vec2Fx, WorldPos};
use game::render::{MaterialId, MaterialUse};
use game::{BlendMode, ClipRect, DrawItem, DrawList, FillShape, Rgba, Space};
use runtime::overlay::copy_frame;
use tool_panel_rig::{Files, live};

fn fill(layer: i8) -> DrawItem {
    DrawItem::Fill {
        center: WorldPos::default(),
        half: Vec2Fx::new(Fx::ONE, Fx::ONE),
        shape: FillShape::Rect,
        color: Rgba::rgb(10, 20, 30),
        layer,
    }
}

fn game_frame() -> DrawList {
    let mut list = DrawList::default();
    let glow = MaterialUse::new(MaterialId::new("glow"), [Fx(5); 4]);
    list.push(1, false, fill(0));
    list.push_clipped(2, true, fill(1), ClipRect::new(4, 5, 60, 70));
    list.push_material(Space::World, 3, false, fill(2), glow);
    list.push_blended(Space::Screen, 4, false, fill(3), BlendMode::Add);
    list.push_flashed(Space::World, 5, true, fill(4), Rgba::rgb(255, 255, 255));
    list.push_in(Space::Screen, 6, false, fill(i8::MAX));
    list
}

#[test]
fn an_open_panel_draws_over_the_same_frame() {
    let (files, live) = (Files::new(), live::<true>());
    let mut panel = files.open(&live);
    let game = game_frame();
    let mut out = game_frame();
    out.push(99, false, fill(9));
    copy_frame(&game, &mut out);
    assert_eq!(out, game, "nothing of the frame before stays");
    panel.draw(&mut out);
    let count = game.items().len();
    assert!(out.items().len() > count + 10);
    assert_eq!(out.items()[..count], *game.items());
    for i in 0..count {
        assert_eq!(out.space(i), game.space(i), "{i}");
        assert_eq!(out.clip(i), game.clip(i), "{i}");
        assert_eq!(out.material(i), game.material(i), "{i}");
        assert_eq!(out.blend(i), game.blend(i), "{i}");
        assert_eq!(out.flash(i), game.flash(i), "{i}");
    }
    // And the panel's own clips are its own, so none of its items is cut by the game's.
    assert!((count..out.items().len()).all(|i| out.clip(i) != game.clip(1)));
}
