//! Finds what lies nearest to a point among many things, each with a box around it.

/// Two opposite corners.
pub type Box3 = [[f64; 3]; 2];

/// Things in a group of this size are looked at one by one.
const FEW: usize = 8;

struct Node {
    around: Box3,
    /// Its things in `order`.
    things: std::ops::Range<usize>,
    /// Its two halves in `nodes`, unless it has few things.
    halves: Option<[usize; 2]>,
}

/// Boxes in groups, the groups in larger ones, and so on.
pub struct BoxTree {
    boxes: Vec<Box3>,
    order: Vec<usize>,
    nodes: Vec<Node>,
}

/// The square of the distance from a point to a box, 0 inside.
fn outside(p: [f64; 3], [low, high]: &Box3) -> f64 {
    let out = [0, 1, 2].map(|k| (low[k] - p[k]).max(p[k] - high[k]).max(0.0));
    out.iter().map(|v| v * v).sum()
}

impl BoxTree {
    pub fn new(boxes: Vec<Box3>) -> BoxTree {
        let order: Vec<usize> = (0..boxes.len()).collect();
        let mut tree = BoxTree {
            boxes,
            order,
            nodes: Vec::new(),
        };
        if !tree.boxes.is_empty() {
            tree.add(0..tree.boxes.len());
        }
        tree
    }

    fn add(&mut self, things: std::ops::Range<usize>) -> usize {
        let mut around = [[f64::INFINITY; 3], [f64::NEG_INFINITY; 3]];
        for &i in &self.order[things.clone()] {
            let [low, high] = self.boxes[i];
            around[0] = [0, 1, 2].map(|k| around[0][k].min(low[k]));
            around[1] = [0, 1, 2].map(|k| around[1][k].max(high[k]));
        }
        let at = self.nodes.len();
        self.nodes.push(Node {
            around,
            things: things.clone(),
            halves: None,
        });
        if things.len() > FEW {
            let wide = [0, 1, 2].map(|k| around[1][k] - around[0][k]);
            let axis = (0..3).fold(0, |a, k| if wide[k] > wide[a] { k } else { a });
            let middle = |i: usize| self.boxes[i][0][axis] + self.boxes[i][1][axis];
            let by = |a: &usize, b: &usize| middle(*a).total_cmp(&middle(*b)).then(a.cmp(b));
            self.order[things.clone()].sort_unstable_by(by);
            let half = things.start + things.len() / 2;
            let halves = [self.add(things.start..half), self.add(half..things.end)];
            self.nodes[at].halves = Some(halves);
        }
        at
    }

    /// The `most` things with the least `far(thing)`, the nearest first and of equal ones the first in the list. It is the
    /// square of the distance to `p`, and never less than to the thing's box.
    pub fn nearest(
        &self,
        p: [f64; 3],
        most: usize,
        mut far: impl FnMut(usize) -> f64,
    ) -> Vec<(f64, usize)> {
        let mut found: Vec<(f64, usize)> = Vec::with_capacity(most + 1);
        let full = |found: &Vec<(f64, usize)>, d: f64| {
            found.len() == most && found.last().is_none_or(|last| d > last.0)
        };
        let mut open: Vec<(f64, usize)> = Vec::new();
        open.extend(self.nodes.first().map(|n| (outside(p, &n.around), 0)));
        while let Some((d, node)) = open.pop() {
            if full(&found, d) {
                continue;
            }
            let node = &self.nodes[node];
            if let Some(halves) = node.halves {
                let mut halves = halves.map(|n| (outside(p, &self.nodes[n].around), n));
                // The nearer one is taken from the end first.
                halves.sort_by(|a, b| b.0.total_cmp(&a.0));
                open.extend(halves);
                continue;
            }
            for &i in &self.order[node.things.clone()] {
                if full(&found, outside(p, &self.boxes[i])) {
                    continue;
                }
                let one = (far(i), i);
                let at = found.partition_point(|f| f.0 < one.0 || (f.0 == one.0 && f.1 < i));
                found.insert(at, one);
                found.truncate(most);
            }
        }
        found
    }
}
