//! Fixed workload ladder, separate from the game fixture and package sizes.
use super::*;
use handheld::fixed::{Fx, Vec2Fx, WorldPos};
use handheld::game::{DrawItem, DrawList, FillShape, Rgba, Space, View, one_bit::OneBit};
use handheld::render_mono::{Renderer, Scene};

fn level(count: u32) -> serde_json::Value {
    let mut times = Vec::with_capacity(120);
    let initial = ALLOC.stats();
    let mut renderer = Renderer::new([400, 240], OneBit::PATTERN);
    let mut list = DrawList::default();
    let mut warmed = initial;
    let mut checksum = 0u32;
    for tick in 0..140u32 {
        #[cfg(target_arch = "wasm32")]
        let start = now();
        #[cfg(not(target_arch = "wasm32"))]
        let start = std::time::Instant::now();
        list.clear();
        for i in 0..count {
            let x = (i * 53 + tick * (1 + i % 5)) % 396 + 2;
            let y = (i * 71 + tick * (1 + i % 3)) % 236 + 2;
            list.push_in(
                Space::Screen,
                i + 1,
                false,
                DrawItem::Fill {
                    center: WorldPos::from_units(Fx::from_int(x as i32), Fx::from_int(y as i32)),
                    half: Vec2Fx::new(Fx::from_int(2), Fx::from_int(2)),
                    shape: FillShape::Rect,
                    color: Rgba::rgb(0, 0, 0),
                    layer: 0,
                },
            );
        }
        let picture = renderer.draw(&Scene {
            list: &list,
            view: View {
                center: WorldPos::default(),
                half_height: Fx::from_int(120),
            },
            background: None,
        });
        #[cfg(target_arch = "wasm32")]
        let ns = ((now() - start) * 1e6).round() as u64;
        #[cfg(not(target_arch = "wasm32"))]
        let ns = start.elapsed().as_nanos() as u64;
        for v in picture.bytes() {
            checksum = checksum.wrapping_mul(16777619) ^ u32::from(*v);
        }
        if tick == 19 {
            warmed = ALLOC.stats();
        }
        if tick >= 20 {
            times.push(ns);
        }
    }
    let end = ALLOC.stats();
    let delta = end - initial;
    let work = end - warmed;
    times.sort_unstable();
    serde_json::json!({"count":count,"frame_median_ns":times[59],"frame_p99_ns":times[118],
        "live_bytes":delta.bytes_allocated-delta.bytes_deallocated,"pixels":checksum,
        "allocations":work.allocations+work.reallocations})
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen)]
pub fn scaling() -> String {
    serde_json::to_string(&[128, 512, 2048, 8192].map(level)).unwrap()
}
