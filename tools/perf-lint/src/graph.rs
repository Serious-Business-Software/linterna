#[cfg(test)]
#[test]
fn nested_across_files() {
    let mut g = Graph::default();
    for (i, s) in [
        "fn draw(){for a in actors {visit_actor(a)}}",
        "fn visit_actor(a:A){step_rig(a)}",
        "fn step_rig(a:A){for b in a.bones{rotate(b)}}",
    ]
    .iter()
    .enumerate()
    {
        let mut file = super::File::default();
        syn::visit::Visit::visit_file(&mut file, &syn::parse_file(s).unwrap());
        g.add(i, &file);
    }
    assert_eq!(
        g.report(&["a.rs".into(), "b.rs".into(), "c.rs".into()])
            .len(),
        1
    );
}

use super::{File, Finding};
use std::collections::{HashMap, HashSet, VecDeque};
struct Node {
    path: usize,
    name: String,
    calls: Vec<(String, usize, Option<usize>)>,
}
#[derive(Default)]
pub struct Graph(Vec<Node>);
impl Graph {
    pub fn add(&mut self, path: usize, file: &File) {
        for f in &file.0 {
            self.0.push(Node {
                path,
                name: f.name.clone(),
                calls: f
                    .calls
                    .iter()
                    .map(|(n, s, l)| (n.clone(), s.start().line, *l))
                    .collect(),
            });
        }
    }
    pub fn merge(&mut self, other: Graph) {
        self.0.extend(other.0)
    }
    // Follow unambiguous names only. Keep one shortest witness per destination,
    // deduplicating cycles and fan-in rather than expanding every possible path.
    pub fn report(&self, paths: &[String]) -> Vec<(usize, Finding)> {
        let mut defs = HashMap::new();
        for (i, f) in self.0.iter().enumerate() {
            // Avoid resolving ubiquitous standard-library calls to unrelated
            // local methods which happen to have a single scanned definition.
            if matches!(
                f.name.as_str(),
                "black_box"
                    | "flatten"
                    | "sqrt"
                    | "unsupported"
                    | "collect"
                    | "filter"
                    | "iter"
                    | "into_iter"
                    | "clone"
                    | "default"
                    | "map"
                    | "next"
                    | "len"
                    | "new"
                    | "get"
                    | "push"
                    | "insert"
                    | "extend"
                    | "as_ref"
                    | "into"
                    | "from"
                    | "zip"
                    | "fold"
                    | "take"
                    | "unwrap"
                    | "expect"
                    | "contains"
                    | "contains_key"
                    | "sort"
                    | "sort_by"
                    | "max"
                    | "min"
                    | "abs"
                    | "powi"
                    | "from_iter"
                    | "copied"
                    | "is_empty"
                    | "join"
                    | "as_slice"
                    | "is_some"
                    | "ok"
                    | "any"
                    | "all"
                    | "find"
                    | "position"
                    | "skip"
                    | "to_vec"
                    | "to_string"
                    | "unwrap_or"
                    | "enumerate"
            ) {
                continue;
            }
            defs.entry(f.name.as_str())
                .and_modify(|v| *v = None)
                .or_insert(Some(i));
        }
        let mut seen = HashSet::new();
        let mut queue = VecDeque::new();
        for (i, f) in self.0.iter().enumerate() {
            for (name, _, outer) in &f.calls {
                if let (Some(line), Some(&Some(j))) = (outer, defs.get(name.as_str()))
                    && i != j
                    && seen.insert((i, j))
                {
                    queue.push_back((i, j, *line, vec![i, j]));
                }
            }
        }
        let mut out = vec![];
        while let Some((root, j, line, chain)) = queue.pop_front() {
            let f = &self.0[j];
            if f.path != self.0[root].path
                && let Some((op, at, _)) = f.calls.iter().find(|(op, _, _)| {
                    matches!(
                        op.as_str(),
                        "for"
                            | "find"
                            | "find_map"
                            | "position"
                            | "rposition"
                            | "ancestors"
                            | "world_affine"
                            | "skin_matrices"
                            | "retain"
                            | "sort"
                            | "sort_by"
                            | "any"
                            | "all"
                            | "while"
                            | "for_each"
                    )
                })
            {
                let names = chain
                    .iter()
                    .map(|&i| self.0[i].name.as_str())
                    .collect::<Vec<_>>()
                    .join(" -> ");
                let caller = &paths[self.0[root].path];
                let cold = caller.contains("/tests/")
                    || caller.contains("/examples/")
                    || caller.contains("/benches/");
                out.push((f.path,Finding{
                    line:*at,column:1,outer:Some(line),function:f.name.clone(),
                    name:format!("{caller}:{line} {names} -> {op}"),
                    rule:"cross-function-n+1",score:if cold{6}else{12},
                    advice:"Repeated caller reaches another traversal. Check trip counts, caching and whether the inputs overlap."
                }));
                continue;
            }
            if chain.len() >= 6 {
                continue;
            }
            for (name, _, _) in &f.calls {
                if let Some(&Some(k)) = defs.get(name.as_str())
                    && k != root
                    && seen.insert((root, k))
                {
                    let mut next = chain.clone();
                    next.push(k);
                    queue.push_back((root, k, line, next));
                }
            }
        }
        out
    }
}

#[test]
fn ambiguous_helpers_are_skipped_and_recursive_search_terminates() {
    let mut graph = Graph::default();
    for (i, src) in [
        "fn render(){for a in actors {cycle(a); helper(a);}}",
        "fn cycle(a:A){cycle(a)} fn helper(a:A){for b in a.bones{work(b)}}",
        "fn helper(a:A){for b in a.bones{work(b)}}",
    ]
    .iter()
    .enumerate()
    {
        let mut file = super::File::default();
        syn::visit::Visit::visit_file(&mut file, &syn::parse_file(src).unwrap());
        graph.add(i, &file);
    }
    assert!(
        graph
            .report(&["a.rs".into(), "b.rs".into(), "c.rs".into()])
            .is_empty()
    );
}
