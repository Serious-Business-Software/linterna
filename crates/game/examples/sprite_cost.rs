use std::{hint::black_box, time::Instant};
fn measure<T>(label: &str, mut f: impl FnMut() -> T) {
    black_box(f());
    let mut times = [0u128; 9];
    for t in &mut times {
        let s = Instant::now();
        black_box(f());
        *t = s.elapsed().as_nanos();
    }
    times.sort_unstable();
    println!("{label} {} ns", times[4]);
}
use game::{Atlas, AtlasSprite};
fn main() {
    for n in [128, 1024, 4096] {
        let sprites = Box::leak(
            (0..n)
                .map(|i| {
                    AtlasSprite::new(Box::leak(format!("sprite-{i:05}").into_boxed_str()), 0, 1)
                })
                .collect::<Vec<_>>()
                .into_boxed_slice(),
        );
        let atlas = Box::leak(Box::new(Atlas {
            pages: &[],
            rects: &[],
            sprites,
        }));
        let id = atlas.sprite("sprite-00000").unwrap();
        measure(&format!("{n} direct"), || {
            for i in 0..1024 {
                black_box(atlas.sprite(black_box(sprites[i * n / 1024].name)));
                black_box(atlas.normal_of(black_box(id)));
            }
        });
        measure(&format!("{n} index build"), || {
            game::draw::AtlasIndex::new(atlas)
        });
        let atlas = game::draw::AtlasIndex::new(atlas);
        let id = atlas.sprite("sprite-00000").unwrap();
        measure(&format!("{n} entries, 1024 names and normals"), || {
            for i in 0..1024 {
                black_box(atlas.sprite(black_box(sprites[i * n / 1024].name)));
                black_box(atlas.normal_of(black_box(id)));
            }
        });
    }
}
