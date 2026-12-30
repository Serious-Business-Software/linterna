//! How many cells each blob of a picture has, when all of them share a number of cells.

use crate::frame3d::{DrawKind3d, Frame3d, quat_mat};
use crate::view3d::ClipView;
use game::d3::{DrawItem3d, DrawList3d};
use std::collections::BTreeMap;

/// The cells along the longest side of each blob, by the place of its item in the list.
///
/// All of them together have about `most` cells. A blob out of view comes after those in view, and a far one after a near
/// one. Each has as many cells as it asked for while there is room, then half as many a side, then a quarter. Only the
/// frames and the list count, so a picture is the same on every machine. The frames are those of all cameras, and a blob
/// has the same skin in each.
pub fn blob_cells(frames: &[Frame3d], list: &DrawList3d, most: u64) -> BTreeMap<u32, u32> {
    // Whether it is out of view, and how far it is, from the camera that shows it best.
    let mut found: BTreeMap<u32, (bool, f32)> = BTreeMap::new();
    for frame in frames {
        let view = ClipView::new(&frame.camera_view_proj);
        for inst in frame.opaque_draws.iter().chain(&frame.transparent_draws) {
            let DrawKind3d::Blob(index) = inst.kind else {
                continue;
            };
            let Some(around) = frame.blobs[index as usize].around() else {
                continue;
            };
            let mut model = quat_mat(inst.rot);
            let [x, y, z] = inst.cam_rel_pos;
            model[3] = [x, y, z, 1.0];
            let unseen = !view.sees(&around.placed(&model));
            let here = (unseen, x.hypot(y).hypot(z));
            let best = found.entry(inst.item_index).or_insert(here);
            if (here.0, here.1) < (best.0, best.1) {
                *best = here;
            }
        }
    }
    let mut order: Vec<(u32, (bool, f32))> = found.into_iter().collect();
    order.sort_by(|(_, a), (_, b)| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    // Few enough for a phone and enough for a shape, whatever a game asks for.
    let asked = |item: u32| match &list.items()[item as usize].2 {
        DrawItem3d::Blob { cells, .. } => u32::from(*cells).clamp(4, 48),
        _ => 4,
    };
    let share = |cells: u32, part: u32| (cells / part).max(4);
    let cost = |cells: u32| u64::from(cells).pow(3);
    let least = order.iter().map(|(item, _)| cost(share(asked(*item), 4)));
    let mut used: u64 = least.sum();
    let mut out = BTreeMap::new();
    for (item, _) in order {
        let cells = asked(item);
        used -= cost(share(cells, 4));
        let fits = |part: &u32| *part == 4 || used + cost(share(cells, *part)) <= most;
        let part = [1, 2, 4].into_iter().find(fits).unwrap_or(4);
        used += cost(share(cells, part));
        out.insert(item, share(cells, part));
    }
    out
}
