//! A clip in virtual pixels as whole pixels of the picture.

use game::{ClipRect, SCREEN_SIZE};

/// `clip`, in virtual screen pixels, as a scissor of the target through the letterbox `area`: each edge at
/// `floor(clamp(f, 0, 1) * n)` of the area (render rule 5), so a clip past the screen stops at the area's edge.
pub fn clip_scissor(clip: ClipRect, area: [u32; 4]) -> [u32; 4] {
    let size = SCREEN_SIZE.map(|v| v as u16);
    clip_scissor_in(clip, area, size, None)
}

/// `clip`, in virtual pixels of a screen of `size`, as a scissor through the placed `frame` (E5 rule 5): each edge
/// at `frame.x + floor(v * bw / w)` across (likewise down), in `i64` with floor division. Without `bleed`, `v` is
/// first clamped to the screen, as `clip_scissor` does; with `bleed`, the pixel edges are clamped to those bounds
/// `[x, y, w, h]` instead, so a clip may reach into the bars.
pub fn clip_scissor_in(
    clip: ClipRect,
    frame: [u32; 4],
    size: [u16; 2],
    bleed: Option<[u32; 4]>,
) -> [u32; 4] {
    let edge = |v: i32, axis: usize| {
        let (screen, n, start) = (
            i64::from(size[axis].max(1)),
            i64::from(frame[axis + 2]),
            i64::from(frame[axis]),
        );
        let v = match bleed {
            None => i64::from(v).clamp(0, screen),
            Some(_) => i64::from(v),
        };
        let px = start + (v * n).div_euclid(screen);
        match bleed {
            None => px,
            Some(b) => px.clamp(
                i64::from(b[axis]),
                i64::from(b[axis]) + i64::from(b[axis + 2]),
            ),
        }
    };
    let (x0, y0) = (i32::from(clip.x), i32::from(clip.y));
    let (x1, y1) = (x0 + i32::from(clip.w), y0 + i32::from(clip.h));
    let [left, right] = [x0, x1].map(|v| edge(v, 0));
    let [top, bottom] = [y0, y1].map(|v| edge(v, 1));
    let u = |v: i64| u32::try_from(v.max(0)).unwrap_or(u32::MAX);
    [u(left), u(top), u(right - left), u(bottom - top)]
}
