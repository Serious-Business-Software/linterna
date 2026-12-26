//! Which items of a draw list each resolved pass draws, and which lights light it (Fixed rules 7, 8 and 10).

use super::{Pass, PlanWarning, Resolved};
use crate::draw_list::{fx_units, visible};
use crate::frame::layer;
use crate::present::relative_units;
use game::render::{RenderPlan, TargetContent, TargetId};
use game::{Color, DrawItem, DrawList, Space, View, WorldPos};

/// The name of an item's kind, as `PlanWarning::MaterialIgnored` reports it.
pub fn kind_name(item: &DrawItem) -> &'static str {
    match item {
        DrawItem::Rect { .. } => "Rect",
        DrawItem::Circle { .. } => "Circle",
        DrawItem::RectEx { .. } => "RectEx",
        DrawItem::Number { .. } => "Number",
        DrawItem::Sprite { .. } => "Sprite",
        DrawItem::SpriteRect { .. } => "SpriteRect",
        DrawItem::SpriteEx { .. } => "SpriteEx",
        DrawItem::Text { .. } => "Text",
        DrawItem::StyledText { .. } => "StyledText",
        DrawItem::Fill { .. } => "Fill",
        DrawItem::Light { .. } => "Light",
        DrawItem::LightEx { .. } => "LightEx",
        DrawItem::Occluder { .. } => "Occluder",
        DrawItem::Target { .. } => "Target",
        DrawItem::Video { .. } => "Video",
        DrawItem::Polygon { .. } => "Polygon",
        DrawItem::Polyline { .. } => "Polyline",
        DrawItem::Mesh { .. } => "Mesh",
    }
}

/// Whether a material can apply to `item` (Fixed rule 10).
pub fn takes_material(item: &DrawItem) -> bool {
    matches!(
        item,
        DrawItem::Sprite { .. }
            | DrawItem::SpriteRect { .. }
            | DrawItem::SpriteEx { .. }
            | DrawItem::Target { .. }
            | DrawItem::Fill { .. }
    )
}

/// The items of `list` that `pass` draws, in draw order (space, then layer, then list order); lights are left out
/// (see `lights`). A `Target` pass with `Layers` content takes the game's world items in its range, and with `List`
/// content its own list (`list` must be that list), world items first; a camera takes the world items in its layers
/// and the screen pass the screen items. A `DrawItem::Target` naming a target this frame does not render, or, inside
/// a target, one that is not lower, is left out with a warning. A material on an item that cannot take one warns.
pub fn items(
    resolved: &Resolved,
    pass: &Pass,
    list: &DrawList,
    warnings: &mut Vec<PlanWarning>,
) -> Vec<usize> {
    let (inside, keep): (Option<TargetId>, &dyn Fn(Space, i8) -> bool) = match pass {
        Pass::Target {
            id,
            content: TargetContent::Layers(r),
            ..
        } => (Some(*id), &|s, l| s == Space::World && r.contains(l)),
        Pass::Target { id, .. } => (Some(*id), &|_, _| true),
        Pass::Camera { layers, .. } => (None, &|s, l| s == Space::World && layers.contains(l)),
        Pass::Screen { .. } => (None, &|s, _| s == Space::Screen),
        _ => return Vec::new(),
    };
    let mut order: Vec<(Space, i8, usize)> = Vec::new();
    for (i, (_, _, item)) in list.items().iter().enumerate() {
        let space = list.space(i);
        if matches!(
            item,
            DrawItem::Light { .. } | DrawItem::LightEx { .. } | DrawItem::Occluder { .. }
        ) || !keep(space, layer(item))
        {
            continue;
        }
        if let DrawItem::Target { target, .. } = item {
            if inside.is_some_and(|t| *target >= t) {
                let w = PlanWarning::TargetNotLower {
                    drawn_in: inside,
                    target: *target,
                };
                warnings.push(w);
                continue;
            }
            if !resolved.has_target(*target) {
                warnings.push(PlanWarning::TargetMissing(*target));
                continue;
            }
        }
        if let Some(m) = list.material(i).filter(|_| !takes_material(item)) {
            let (material, item) = (m.material.name(), kind_name(item));
            warnings.push(PlanWarning::MaterialIgnored { material, item });
        }
        order.push((space, layer(item), i));
    }
    order.sort_unstable();
    order.into_iter().map(|o| o.2).collect()
}

/// `order`, the indices of `list`'s items in draw order, cut into runs that draw with the same edges, each with
/// whether its screen items show past the frame of a screen of `size` virtual pixels (`DrawList::past_frame`). It is
/// one run unless such an item really leaves the frame, so a pad that is all inside costs nothing.
pub fn frame_runs(list: &DrawList, order: Vec<usize>, size: [u16; 2]) -> Vec<(bool, Vec<usize>)> {
    let past = |i: usize| list.is_past_frame(i) && list.space(i) == Space::Screen;
    if !order
        .iter()
        .any(|&i| past(i) && leaves(&list.items()[i].2, size))
    {
        return vec![(false, order)];
    }
    let runs = order.chunk_by(|&a, &b| past(a) == past(b));
    runs.map(|run| (past(run[0]), run.to_vec())).collect()
}

/// Whether `item` may show outside a screen of `size` virtual pixels: only a fill's edges are worked out.
fn leaves(item: &DrawItem, size: [u16; 2]) -> bool {
    let DrawItem::Fill { center, half, .. } = item else {
        return true;
    };
    let from_zero = WorldPos::default().delta_to(*center);
    [
        (from_zero.x, half.x, size[0]),
        (from_zero.y, half.y, size[1]),
    ]
    .into_iter()
    .any(|(at, half, size)| {
        let (at, half) = (i64::from(at.0), i64::from(half.0));
        at - half < 0 || at + half > i64::from(size) << 16
    })
}

/// The world lights of `list` that reach the view of a camera or target pass, in list order, culled as the light
/// buffer culls them: a clear, zero intensity or zero radius light, or one whose reach misses the view, is left out.
pub fn lights(pass: &Pass, list: &DrawList, game_view: &View) -> Vec<usize> {
    lights_in(pass, list, game_view, [0.0; 4])
}

/// `lights` culled against the pass's camera on a screen with covered edges (`Pass::projection_in`).
pub fn lights_in(pass: &Pass, list: &DrawList, game_view: &View, safe: [f32; 4]) -> Vec<usize> {
    let Some(camera) = pass.projection_in(game_view, safe) else {
        return Vec::new();
    };
    let lit = |i: usize, item: &DrawItem| {
        let (center, radius, color, intensity) = match item {
            DrawItem::Light {
                center,
                radius,
                color,
                intensity,
            }
            | DrawItem::LightEx {
                center,
                radius,
                color,
                intensity,
                ..
            } => (center, radius, color, intensity),
            _ => return false,
        };
        let r = fx_units(*radius);
        let rel = relative_units(*center, camera.center);
        list.space(i) == Space::World
            && *color != Color::Clear
            && *intensity > 0
            && r > 0.0
            && visible(&camera, rel, [r, r])
    };
    let items = list.items().iter().enumerate();
    items
        .filter(|(i, e)| lit(*i, &e.2))
        .map(|(i, _)| i)
        .collect()
}

/// The world-space occluders of `list`, in list order.
pub fn occluders(list: &DrawList) -> Vec<usize> {
    list.items()
        .iter()
        .enumerate()
        .filter(|(i, e)| list.space(*i) == Space::World && matches!(e.2, DrawItem::Occluder { .. }))
        .map(|(i, _)| i)
        .collect()
}

/// The previous and current lists of target `id` for interpolation: its list in `prev` when it was declared there,
/// else the current list again (no interpolation). `None` when `curr` does not declare it.
pub fn target_lists<'a>(
    prev: &'a RenderPlan,
    curr: &'a RenderPlan,
    id: TargetId,
) -> Option<(&'a DrawList, &'a DrawList)> {
    let find = |p: &'a RenderPlan| p.targets().iter().find(|t| t.0 == id).map(|t| &t.2);
    let now = find(curr)?;
    Some((find(prev).unwrap_or(now), now))
}
