//! The room graph (contract rules 9, 10, 10a and 11).

use std::collections::{BTreeMap, BTreeSet};

use fixed::Rng;

use super::{Failure, Range, Recipe, RoomError, RoomTemplate, TemplateSet};

/// The graph stream of an attempt (rule 10).
pub const GRAPH_STREAM: u32 = 1;

/// One room of the level graph, numbered in creation order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GraphNode {
    pub tag: String,
    pub parent: Option<u32>,
    pub depth: u32,
    pub required: bool,
    pub main_path: bool,
}

/// One draw of an inclusive range (rule 10a).
pub fn draw_range(rng: &mut Rng, [lo, hi]: Range) -> u32 {
    rng.range(lo as i32, hi as i32 + 1) as u32
}

/// One weighted pick (rule 10a): the index of the first item whose running total exceeds the draw.
pub fn pick_weighted(rng: &mut Rng, weights: &[u32]) -> usize {
    let sum: u32 = weights.iter().sum();
    let r = rng.below(sum);
    let mut total = 0;
    weights
        .iter()
        .position(|&w| {
            total += w;
            total > r
        })
        .unwrap_or(0)
}

impl Recipe {
    /// Every tag the recipe can ask a room for.
    pub fn tags(&self) -> BTreeSet<&str> {
        let main = self.main.iter().map(|s| s.tag.as_str());
        let corridor = self.corridors.iter().map(|c| c.tag.as_str());
        let branches = self
            .branches
            .iter()
            .flat_map(|b| [Some(b.tag.as_str()), b.filler.as_deref()]);
        main.chain(corridor).chain(branches.flatten()).collect()
    }

    /// The templates with `tag` and every `require_tags` tag, in id order.
    pub fn usable<'a>(
        &'a self,
        templates: &'a TemplateSet,
        tag: &'a str,
    ) -> impl Iterator<Item = &'a RoomTemplate> + 'a {
        templates.templates().iter().filter(move |t| {
            t.tags.contains(tag) && self.require_tags.iter().all(|r| t.tags.contains(r))
        })
    }

    /// Rule 9 against a template set: every tag has a usable template, and every table a usable
    /// template's objects name exists.
    pub fn check_templates(&self, templates: &TemplateSet) -> Result<(), RoomError> {
        for tag in self.tags() {
            let mut usable = self.usable(templates, tag).peekable();
            if usable.peek().is_none() {
                let message = format!("no usable template has the tag {tag:?}");
                return Err(RoomError::recipe("main", message));
            }
            for t in usable {
                let named = t.objects.iter().filter_map(|o| o.table.as_ref());
                if let Some(table) = named.into_iter().find(|n| !self.tables.contains_key(*n)) {
                    let message = format!("template {:?} names the missing table {table:?}", t.id);
                    return Err(RoomError::recipe("tables", message));
                }
                if let Err(why) = super::check_spots(t, self.movement) {
                    let message = format!("template {:?}: {why}", t.id);
                    return Err(RoomError::recipe("movement", message));
                }
            }
        }
        Ok(())
    }
}

/// Builds the room graph of one attempt (rule 11). The recipe must have passed
/// `check_templates` against `templates`.
pub fn build_graph(
    recipe: &Recipe,
    templates: &TemplateSet,
    sub_seed: u32,
) -> Result<Vec<GraphNode>, Failure> {
    let mut rng = Rng::with_stream(sub_seed, GRAPH_STREAM);
    let mut nodes: Vec<GraphNode> = Vec::new();
    let node = |tag: &str, parent: Option<u32>, required: bool, main_path: bool| GraphNode {
        tag: tag.to_owned(),
        parent,
        depth: 0,
        required,
        main_path,
    };
    for step in &recipe.main {
        for _ in 0..draw_range(&mut rng, step.count) {
            let parent = nodes.len().checked_sub(1).map(|p| p as u32);
            nodes.push(node(&step.tag, parent, true, true));
        }
    }
    if let Some(c) = &recipe.corridors {
        for child in 1..nodes.len() {
            if !rng.chance(c.chance[0], c.chance[1]) {
                continue;
            }
            for _ in 0..draw_range(&mut rng, [1, c.max_run]) {
                let parent = nodes[child].parent;
                nodes[child].parent = Some(nodes.len() as u32);
                nodes.push(node(&c.tag, parent, true, true));
            }
        }
    }
    let mut capacity = BTreeMap::new();
    for tag in recipe.tags() {
        let doors = recipe.usable(templates, tag).map(|t| t.doors.len());
        capacity.insert(tag, doors.max().unwrap_or(0) as u32);
    }
    let degree = |nodes: &[GraphNode], i: usize| {
        let children = nodes.iter().filter(|n| n.parent == Some(i as u32)).count();
        children as u32 + u32::from(nodes[i].parent.is_some())
    };
    for (b_index, b) in recipe.branches.iter().enumerate() {
        for _ in 0..draw_range(&mut rng, b.count) {
            let depth = draw_range(&mut rng, b.depth);
            let candidates: Vec<usize> = (0..nodes.len())
                .filter(|&i| b.from.contains(&nodes[i].tag))
                .filter(|&i| capacity[nodes[i].tag.as_str()] > degree(&nodes, i))
                .collect();
            if candidates.is_empty() {
                let why = format!("branch {b_index} ({:?}) has nowhere to attach", b.tag);
                return Err(Failure::Graph(why));
            }
            let mut parent = candidates[rng.below(candidates.len() as u32) as usize] as u32;
            for k in 0..depth {
                let filler = b.filler.as_deref().unwrap_or(&b.tag);
                let tag = if k + 1 == depth {
                    b.tag.as_str()
                } else {
                    filler
                };
                nodes.push(node(tag, Some(parent), b.required, false));
                parent = nodes.len() as u32 - 1;
            }
        }
    }
    for i in 0..nodes.len() {
        let mut depth = 0;
        let mut at = nodes[i].parent;
        while let Some(p) = at {
            depth += 1;
            at = nodes[p as usize].parent;
        }
        nodes[i].depth = depth;
    }
    for r in &recipe.require {
        let n = nodes.iter().filter(|n| n.tag == r.tag).count() as u32;
        if n < r.count[0] || n > r.count[1] {
            let why = format!("{n} rooms tagged {:?}, outside {:?}", r.tag, r.count);
            return Err(Failure::Graph(why));
        }
    }
    Ok(nodes)
}
