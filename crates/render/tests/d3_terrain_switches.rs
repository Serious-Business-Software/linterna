//! Many pieces of ground in one frame, each with its own shape and with parts seen from one side or from both. Every
//! part must be drawn from its own piece and with its own culling, whatever was drawn before it.

use fixed::{Angle, Fx, Vec3Fx, WorldPos3};
use game::d3::{
    Camera3d, DrawItem3d, DrawList3d, Environment3d, HeightFieldSpec, Light3dKind, Material3d,
    Projection3d, Shading3d, Sky3d, TileExtrusionSpec,
};
use game::{Color, DrawList};
use render::capture::Capturer;

const SIZE: [u32; 2] = [320, 320];
/// The pieces lie on a grid of 5 by 5, 8 units apart, and a unit is 8 pixels wide.
const SIDE: i32 = 5;
const APART: i32 = 8;
const PIXELS: i32 = 8;

/// The materials: each its own colour, every second one seen from both sides.
const COLORS: [Color; 6] = [
    Color::White,
    Color::Red,
    Color::Green,
    Color::Blue,
    Color::Yellow,
    Color::Cyan,
];

fn material(k: usize, shading: Shading3d) -> Material3d {
    Material3d {
        double_sided: k % 2 == 1,
        shading,
        ..Material3d::pbr(COLORS[k])
    }
}

fn pick(seed: u32, piece: i32, n: u32, below: u32) -> u32 {
    fixed::rand_below(fixed::rand(seed, piece as u32, n, 15), below)
}

/// A piece of ground: its corner, its size in cells, and the material of each cell, none for a hole.
struct Piece {
    at: [i32; 2],
    size: [i32; 2],
    cells: Vec<Option<usize>>,
    /// Made as a height field, all of one material and without holes.
    field: bool,
}

fn pieces(seed: u32) -> Vec<Piece> {
    (0..SIDE * SIDE)
        .map(|p| {
            let size = [0, 1].map(|n| 1 + pick(seed, p, n, 6) as i32);
            let field = pick(seed, p, 2, 5) == 0;
            let one = pick(seed, p, 3, 6) as usize;
            // Some pieces have one part, and others up to six.
            let several = pick(seed, p, 4, 4) != 0;
            let cells = (0..(size[0] * size[1]) as u32)
                .map(|c| match pick(seed, p, 10 + c, 7) as usize {
                    _ if field || !several => Some(one),
                    6 => None,
                    k => Some(k),
                })
                .collect();
            Piece {
                at: [p % SIDE, p / SIDE].map(|i| i * APART - SIDE * APART / 2),
                size,
                cells,
                field,
            }
        })
        .collect()
}

fn item(piece: &Piece, seed: u32, shading: Shading3d) -> DrawItem3d {
    let [x, z] = piece.at.map(Fx::from_int);
    let origin = WorldPos3::from_units(x, Fx::ZERO, z);
    let [cols, rows] = piece.size.map(|n| n as u16);
    if piece.field {
        return DrawItem3d::HeightField {
            spec: HeightFieldSpec {
                revision: u64::from(seed),
                origin,
                cols: cols + 1,
                rows: rows + 1,
                cell_size: Fx::ONE,
                heights: vec![Fx::ONE; usize::from((cols + 1) * (rows + 1))],
                material: material(piece.cells[0].unwrap(), shading),
            },
            cast_shadows: true,
        };
    }
    let cells = piece.cells.iter().enumerate();
    DrawItem3d::TileExtrusion {
        spec: TileExtrusionSpec {
            revision: u64::from(seed),
            origin,
            cols,
            rows,
            cell_size: Fx::ONE,
            step_height: Fx::ONE,
            heights: cells
                .map(|(i, c)| c.map_or(0, |_| 1 + (i % 3) as u16))
                .collect(),
            materials: (0..6).map(|k| material(k, shading)).collect(),
            cell_materials: piece.cells.iter().map(|c| c.unwrap_or(0) as u16).collect(),
        },
        cast_shadows: true,
    }
}

fn straight(from: i32) -> Camera3d {
    Camera3d::look_at(
        WorldPos3::from_units(Fx::ZERO, Fx::from_int(from), Fx::ZERO),
        WorldPos3::ORIGIN,
        Vec3Fx::Z,
        Projection3d::Orthographic {
            half_height: Fx::from_int(SIZE[1] as i32 / PIXELS / 2),
            near: Fx::ONE,
            far: Fx::from_int(100),
        },
    )
}

fn scene(camera: Camera3d, items: impl IntoIterator<Item = (u32, DrawItem3d)>) -> DrawList3d {
    let mut list = DrawList3d::default();
    list.set_camera(camera);
    list.set_environment(Environment3d {
        sky: Sky3d::Solid(Color::Black),
        ..Environment3d::default()
    });
    for (id, item) in items {
        list.push(id, item);
    }
    list
}

fn apart(a: [u8; 4], b: [u8; 4]) -> u8 {
    (0..4).map(|i| a[i].abs_diff(b[i])).max().unwrap()
}

/// What each material looks like alone in a frame, and what nothing looks like.
fn swatches(cap: &mut Capturer) -> Vec<[u8; 4]> {
    let mut out: Vec<[u8; 4]> = (0..6)
        .map(|k| {
            let piece = Piece {
                at: [-2, -2],
                size: [4, 4],
                cells: vec![Some(k); 16],
                field: false,
            };
            let only = item(&piece, 1000 + k as u32, Shading3d::Unlit);
            let list = scene(straight(50), [(900 + k as u32, only)]);
            let image = cap.capture_3d(&list, &DrawList::default(), SIZE).unwrap();
            image.pixel(SIZE[0] / 2 + 3, SIZE[1] / 2 + 3)
        })
        .collect();
    let empty = scene(straight(50), []);
    let image = cap.capture_3d(&empty, &DrawList::default(), SIZE).unwrap();
    out.push(image.pixel(5, 5));
    for a in 0..out.len() {
        for b in 0..a {
            assert!(apart(out[a], out[b]) > 20, "swatches {a} and {b}");
        }
    }
    out
}

#[test]
fn each_part_has_its_own_shape_colour_and_sides() {
    let mut cap = Capturer::new().unwrap();
    let swatches = swatches(&mut cap);
    let nothing = swatches[6];
    for seed in 0..6 {
        let pieces = pieces(seed);
        for from in [50, -50] {
            let items = (0..).zip(pieces.iter().map(|p| item(p, seed, Shading3d::Unlit)));
            let list = scene(straight(from), items);
            let image = cap.capture_3d(&list, &DrawList::default(), SIZE).unwrap();
            let (mut drawn, mut culled) = (0, 0);
            for p in &pieces {
                // The whole place of the piece, also where it has no cells.
                for z in 0..APART {
                    for x in 0..APART {
                        let inside = x < p.size[0] && z < p.size[1];
                        let cell = inside
                            .then(|| p.cells[(z * p.size[0] + x) as usize])
                            .flatten();
                        // From below, only parts seen from both sides show.
                        let shown = cell.filter(|k| from > 0 || k % 2 == 1);
                        drawn += u32::from(shown.is_some());
                        culled += u32::from(shown.is_none() && cell.is_some());
                        // The middle of the cell. Looking down with z up in the picture, x runs to the left.
                        let right = (p.at[0] + x) * PIXELS + PIXELS / 2;
                        let right = if from > 0 { -right } else { right };
                        let px = SIZE[0] as i32 / 2 + right;
                        let py = SIZE[1] as i32 / 2 - (p.at[1] + z) * PIXELS - PIXELS / 2;
                        let found = image.pixel(px as u32, py as u32);
                        // The same colour may round to the next number somewhere else in the picture.
                        assert!(
                            apart(found, shown.map_or(nothing, |k| swatches[k])) <= 2,
                            "scene {seed} from {from}, piece at {:?}, cell {x} {z}: {found:?}",
                            p.at
                        );
                    }
                }
            }
            assert!(drawn > 50 && (from > 0 || culled > 50), "{drawn} {culled}");
        }
    }
}

#[test]
fn a_lit_picture_with_shadows_does_not_depend_on_the_order() {
    let mut cap = Capturer::new().unwrap();
    let camera = Camera3d::look_at(
        WorldPos3::from_units(Fx::from_int(6), Fx::from_int(22), Fx::from_int(30)),
        WorldPos3::ORIGIN,
        Vec3Fx::Y,
        Projection3d::Perspective {
            fov_y: Angle::from_degrees(60),
            near: Fx::ONE,
            far: Fx::from_int(100),
        },
    );
    for seed in 20..24 {
        let pieces = pieces(seed);
        let count = pieces.len();
        let mut draw = |order: &dyn Fn(usize) -> usize, shadows| {
            let items = (0..count).map(|i| {
                let k = order(i);
                (k as u32, item(&pieces[k], seed, Shading3d::Pbr))
            });
            let mut list = scene(camera, items);
            list.push(
                99,
                DrawItem3d::Light {
                    kind: Light3dKind::Directional {
                        direction: Vec3Fx::new(Fx::ONE, -Fx::ONE, Fx::ratio(-1, 2))
                            .normalize_or_zero(),
                    },
                    color: Color::White,
                    intensity: Fx::from_int(3),
                    shadows,
                },
            );
            let image = cap.capture_3d(&list, &DrawList::default(), SIZE).unwrap();
            image.pixels
        };
        let first = draw(&|i| i, true);
        assert!(first == draw(&|i| count - 1 - i, true), "scene {seed}");
        assert!(first == draw(&|i| (i * 7 + 3) % count, true), "{seed}");
        assert!(first != draw(&|i| i, false), "scene {seed} has no shadows");
    }
}
