//! Models whose finer parts are loaded as cameras need them.

use assets3d::{PAGE_INDICES, Page3d, PagedPart3d};
use render_core::clusters3d::{Cluster, ClusterTree};
use render_core::view3d::Box3;

/// How many indices apart two pages of a part are counted. More than a page has, so that no draw joins two.
const APART: u32 = PAGE_INDICES as u32 + 3;

/// What is needed to load the pages of a part.
pub struct StreamedPart3d {
    pub pages: Vec<Page3d>,
}

impl StreamedPart3d {
    pub(super) fn new(part: PagedPart3d, coarse: u32) -> Option<(StreamedPart3d, ClusterTree)> {
        let first = coarse.checked_add(3)?;
        let last = APART.checked_mul(u32::try_from(part.pages.len()).ok()?)?;
        last.checked_add(first)?;
        let (group_pages, errors): (Vec<u32>, Vec<f32>) = (part
            .groups
            .iter()
            .map(|(g, page)| (page, f32::from_bits(g.error))))
        .unzip();
        let (mut next, mut before) = (0, None);
        let clusters = part.clusters.iter().map(|c| {
            let page = c.used_by.map(|g| group_pages[g as usize]);
            if page != before {
                next = page.map_or(0, |page| first + page * APART);
                before = page;
            }
            next += c.count;
            Cluster {
                made_by: c.made_by,
                used_by: c.used_by,
                first: next - c.count,
                count: c.count,
            }
        });
        let corners = part.clusters.iter().map(|c| c.corners);
        let boxes = corners.map(|c| Box3::around(c.map(|c| c.map(f32::from_bits))));
        let boxes = boxes.collect::<Option<_>>()?;
        let tree = ClusterTree::with_boxes(&errors, clusters.collect(), boxes)?;
        let part = StreamedPart3d { pages: part.pages };
        Some((part, tree))
    }
}
