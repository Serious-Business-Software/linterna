//! Sprites turned, stretched and mirrored, and textured meshes.

mod atlas;
mod golden;

use atlas::{Art, at, atlas, draw, half};
use fixed::{Angle, Fx, Vec2Fx};
use game::one_bit::OneBit;
use game::{Color, DrawItem, DrawList, Rgba, Space, SpriteId};
use render_mono::{Frame, Renderer};

/// A letter F, which looks different every way round, 8 by 8, black on white.
fn letter(x: u16, y: u16) -> [u8; 2] {
    let rows = [0x00, 0x7c, 0x40, 0x78, 0x40, 0x40, 0x40, 0x00];
    [
        255 * u8::from(rows[usize::from(y)] >> (7 - x) & 1 == 0),
        255,
    ]
}

#[derive(Clone, Copy)]
struct Turn {
    degrees: i32,
    scale: [i32; 2],
    flip: [bool; 2],
}

const PLAIN: Turn = Turn {
    degrees: 0,
    scale: [1, 1],
    flip: [false; 2],
};

fn turned(sprite: SpriteId, x: i32, y: i32, turn: Turn) -> DrawItem {
    let [w, h] = sprite.size(0);
    DrawItem::SpriteEx {
        center: at(x, y),
        half: half(w, h),
        angle: Angle::from_degrees(turn.degrees),
        scale: Vec2Fx::new(Fx::from_int(turn.scale[0]), Fx::from_int(turn.scale[1])),
        sprite,
        frame: 0,
        flip_x: turn.flip[0],
        flip_y: turn.flip[1],
        tint: Color::White,
        layer: 0,
    }
}

fn frame(space: Space, items: Vec<DrawItem>) -> Frame {
    let mut list = DrawList::default();
    items
        .into_iter()
        .for_each(|item| list.push_in(space, 1, false, item));
    let mut renderer = Renderer::new([32, 32], OneBit::PATTERN);
    draw(&mut renderer, &list);
    assert_eq!(renderer.report().found().count(), 0);
    renderer.frame().clone()
}

/// The 8 by 8 pixels in the middle, with `true` for black.
fn middle(frame: &Frame) -> Vec<Vec<bool>> {
    let row = |y| (12..20).map(|x| !frame.white(x, y)).collect();
    (12..20).map(row).collect()
}

#[test]
fn quarter_turns_go_against_the_clock_in_both_spaces() {
    let id = atlas(&[Art::new([8, 8], 1, letter)]);
    let first = |x: usize, y: usize| letter(x as u16, y as u16)[0] == 0;
    for (space, x, y) in [(Space::World, 0, 0), (Space::Screen, 16, 16)] {
        let seen = |degrees| {
            middle(&frame(
                space,
                vec![turned(id, x, y, Turn { degrees, ..PLAIN })],
            ))
        };
        let [none, quarter, half, three] = [0, 90, 180, 270].map(seen);
        for (c, r) in (0..8).flat_map(|r| (0..8).map(move |c| (c, r))) {
            assert_eq!(none[r][c], first(c, r));
            // The top of the picture goes to the left.
            assert_eq!(quarter[r][c], first(7 - r, c), "{c}, {r}");
            assert_eq!(half[r][c], first(7 - c, 7 - r));
            assert_eq!(three[r][c], first(r, 7 - c));
        }
    }
}

#[test]
fn flips_mirror_before_the_turn_and_a_negative_scale_does_not() {
    let id = atlas(&[Art::new([8, 8], 1, letter)]);
    let seen = |turn| middle(&frame(Space::World, vec![turned(id, 0, 0, turn)]));
    let plain = seen(PLAIN);
    let across: Vec<Vec<bool>> = plain
        .iter()
        .map(|r| r.iter().rev().copied().collect())
        .collect();
    let down: Vec<Vec<bool>> = plain.iter().rev().cloned().collect();
    for degrees in [0, 90, 180, 37] {
        let flipped = |flip| {
            seen(Turn {
                degrees,
                flip,
                ..PLAIN
            })
        };
        assert_ne!(flipped([true, false]), flipped([false, true]), "{degrees}");
        // As in the colour renderer, a scale is only a size.
        let scale = [-1, -1];
        assert_eq!(
            seen(Turn {
                degrees,
                scale,
                ..PLAIN
            }),
            flipped([false; 2]),
            "{degrees}"
        );
    }
    let flipped = |degrees, flip| {
        seen(Turn {
            degrees,
            flip,
            ..PLAIN
        })
    };
    assert_eq!(
        [flipped(0, [true, false]), flipped(0, [false, true])],
        [across.clone(), down.clone()]
    );
    assert_eq!(
        [flipped(180, [true, false]), flipped(180, [false, true])],
        [down, across]
    );
}

/// A square of the whole image in two triangles, 8 units a side, as a mesh.
fn mesh(sprite: SpriteId, x: i32, y: i32, down: i32) -> DrawItem {
    let v = |x: i32, y: i32| Vec2Fx::new(Fx::from_int(x), Fx::from_int(y * down));
    let end = u16::MAX;
    DrawItem::Mesh {
        origin: at(x, y),
        sprite,
        frame: 0,
        points: vec![v(-4, -4), v(4, -4), v(4, 4), v(-4, 4)],
        uvs: vec![[0, 0], [end, 0], [end, end], [0, end]],
        indices: vec![0, 1, 2, 3, 0, 2, 1],
        tint: Rgba::rgb(255, 255, 255),
        layer: 0,
    }
}

#[test]
fn a_flat_mesh_is_the_sprite() {
    let id = atlas(&[Art::new([8, 8], 1, letter)]);
    let plain = frame(Space::World, vec![turned(id, 0, 0, PLAIN)]);
    assert_eq!(frame(Space::World, vec![mesh(id, 0, 0, -1)]), plain);
    assert_eq!(frame(Space::Screen, vec![mesh(id, 16, 16, 1)]), plain);
}

type Change = dyn Fn(&mut Vec<Vec2Fx>, &mut Vec<[u16; 2]>, &mut Vec<u16>);

#[test]
fn meshes_that_cannot_be_drawn_and_flat_triangles_draw_nothing() {
    let id = atlas(&[Art::new([8, 8], 1, |_, _| [0, 255])]);
    const FAR: Vec2Fx = Vec2Fx::new(Fx(i32::MAX), Fx(i32::MIN));
    let edit = |change: &Change| {
        let mut item = mesh(id, 0, 0, -1);
        if let DrawItem::Mesh {
            points,
            uvs,
            indices,
            ..
        } = &mut item
        {
            change(points, uvs, indices);
        }
        frame(Space::World, vec![item])
    };
    let white = Frame::new([32, 32]);
    assert_eq!(edit(&|_, uvs, _| uvs.truncate(3)), white);
    assert_eq!(edit(&|_, _, indices| indices.push(9)), white);
    assert_eq!(
        edit(&|points, _, _| points.iter_mut().for_each(|p| p.y = p.x)),
        white
    );
    assert_ne!(edit(&|points, _, _| points[2] = FAR), white);
}

#[test]
fn a_page_of_turned_sprites() {
    let shaded = |x: u16, y: u16| {
        let edge = x < 2 || y < 2 || x > 37 || y > 27;
        let light = if edge { 0 } else { 60 + x * 3 + y * 2 };
        [light as u8, 255 * u8::from(x + y > 8 && x + 29 - y > 8)]
    };
    let id = atlas(&[Art::new([40, 30], 1, shaded), Art::new([8, 8], 1, letter)]);
    let letter = SpriteId::new(id.atlas(), 1);
    let mut list = DrawList::default();
    let mut put = |item| list.push_in(Space::Screen, 1, false, item);
    for i in 0..6 {
        let turn = Turn {
            degrees: i * 25,
            ..PLAIN
        };
        put(turned(id, 40 + i * 62, 40, turn));
        let scale = [2 + i % 3, 6 - i];
        put(turned(letter, 40 + i * 62, 110, Turn { scale, ..turn }));
    }
    // A flag of six columns, bent.
    let (mut points, mut uvs, mut indices) = (Vec::new(), Vec::new(), Vec::new());
    for i in 0..7_i32 {
        let sway = Angle::from_degrees(i * 60).sin().mul(Fx::from_int(12));
        for side in [0, 1] {
            points.push(Vec2Fx::new(
                Fx::from_int(i * 40),
                Fx::from_int(side * 70).add(sway),
            ));
            uvs.push([(i * 65535 / 6) as u16, side as u16 * 65535]);
        }
        let n = i as u16 * 2;
        if i < 6 {
            indices.extend([n, n + 1, n + 2, n + 1, n + 3, n + 2]);
        }
    }
    put(DrawItem::Mesh {
        origin: at(80, 158),
        sprite: id,
        frame: 0,
        points,
        uvs,
        indices,
        tint: Rgba::rgb(255, 255, 255),
        layer: 0,
    });
    let mut renderer = Renderer::new([400, 240], OneBit::PATTERN);
    draw(&mut renderer, &list);
    golden::check("turned", renderer.frame());
}
