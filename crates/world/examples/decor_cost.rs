//! Time variant selection and the entire room decoration pass independently.
use std::{hint::black_box, time::Instant};
use world::rooms::{DecorMask, DecorPass, Level, PlacedRoom, decorate};
use world::{Chunk, Tile, TileCoord, TileMap, TileRect, blob_index};

fn measure(name: &str, mut run: impl FnMut()) {
    let mut times = [0; 15];
    run();
    for t in &mut times {
        let start = Instant::now();
        run();
        *t = start.elapsed().as_nanos();
    }
    times.sort_unstable();
    println!("{name},{}", times[7]);
}

fn main() {
    let masks: Vec<u8> = (0..=u16::MAX)
        .map(|i| (i as u8).wrapping_mul(157))
        .collect();
    measure("65536 masks", || {
        let sum: u32 = black_box(&masks)
            .iter()
            .map(|&m| u32::from(blob_index(m)))
            .sum();
        black_box(sum);
    });
    for n in [32, 96] {
        let rect = TileRect {
            min: TileCoord { x: 0, y: 0 },
            size: [n; 2],
        };
        let mut tiles = TileMap::new(0, 0, |_, _| Chunk::filled(Tile::EMPTY));
        for y in 0..n as i32 {
            for x in 0..n as i32 {
                if fixed::rand(1, x as u32, y as u32, 0) & 1 != 0 {
                    tiles.set(
                        TileCoord { x, y },
                        Tile {
                            id: 1,
                            solid: true,
                            opaque: true,
                        },
                    );
                }
            }
        }
        let mut level = Level {
            seed: 0,
            attempt: 0,
            sub_seed: 0,
            recipe: String::new(),
            bounds: rect,
            tiles,
            layers: Default::default(),
            rooms: vec![PlacedRoom {
                node: 0,
                template: String::new(),
                tag: String::new(),
                rect,
                parent: None,
                depth: 0,
                required: true,
                main_path: true,
                variants: Default::default(),
            }],
            links: vec![],
            objects: vec![],
            start: None,
            exit: None,
            stats: Default::default(),
        };
        for mask in [DecorMask::Blob, DecorMask::Edge] {
            let name = format!("{mask:?} {n} × {n}");
            let passes = [DecorPass::Autotile {
                layer: "stone".into(),
                mask,
                first: 1,
            }];
            measure(&name, || {
                level.layers.clear();
                decorate(&mut level, &passes);
                black_box(&level.layers);
            });
        }
    }
}
