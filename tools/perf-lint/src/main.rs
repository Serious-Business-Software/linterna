#![forbid(unsafe_code)]
//! Engine-specific Rust performance review. See README for scope and ranking.
use proc_macro2::Span;
use serde_json::json;
use std::{collections::BTreeMap, env, fs, path::Path};
use syn::{
    Expr,
    visit::{self, Visit},
};
mod engine;
mod graph;
mod inventory;
mod profile;
mod shader;
#[cfg(test)]
mod tests;

struct Finding {
    line: usize,
    column: usize,
    outer: Option<usize>,
    function: String,
    name: String,
    rule: &'static str,
    advice: &'static str,
    score: u8,
}

// Only repeated sites or frame-sensitive functions reach this table.
// The boolean distinguishes repeated work from once-per-frame work.
fn classify(name: &str, repeat: bool) -> Option<(&'static str, u8, &'static str)> {
    Some(match name {
        "find" | "find_map" | "position" | "rposition" | "any" | "all" | "max_by_key"
        | "min_by_key" | "rfind" | "contains"
            if repeat =>
        {
            (
                "rescan",
                7,
                "Check for N×M scans. Index by stable ID or merge sorted inputs if the receiver is linear and large.",
            )
        }
        "query" | "query_one" | "fetch" | "load_asset" | "read_asset" | "load_texture"
        | "ray_cast" | "raycast" | "query_aabb"
            if repeat =>
        {
            (
                "query",
                8,
                "Check N+1 queries. Batch requests or share a spatial index or asset handle.",
            )
        }
        "remove" | "insert" | "drain" | "split_off" if repeat => (
            "shift",
            2,
            "Check for shifting a Vec tail. Compact once, use a deque or swap-remove only when order permits.",
        ),
        "sort"
        | "sort_by"
        | "sort_by_key"
        | "sort_unstable"
        | "sort_unstable_by"
        | "sort_unstable_by_key"
        | "sort_by_cached_key" => (
            "sort",
            4,
            "Check sort size and key cost. Maintain order or cache keys while preserving deterministic ties.",
        ),
        "collect"
        | "to_vec"
        | "to_owned"
        | "into_boxed_slice"
        | "to_string"
        | "vec!"
        | "format!"
        | "Box::new"
        | "Arc::new"
        | "Rc::new"
        | "Vec::with_capacity"
        | "HashMap::with_capacity"
        | "String::with_capacity" => (
            "allocate",
            4,
            "Check heap traffic. Borrow, stream, reserve or reuse a cleared scratch buffer.",
        ),
        "clone" | "clone_from_slice" | "copy_from_slice" | "extend_from_slice" if repeat => (
            "copy",
            2,
            "Check bytes copied or shared-pointer churn. Pass slices or retain stable handles.",
        ),
        "create_buffer"
        | "create_buffer_init"
        | "create_texture"
        | "create_bind_group"
        | "create_bind_group_layout"
        | "create_sampler"
        | "create_query_set" => (
            "gpu-resource",
            8,
            "Inspect cache misses. Grow persistent buffers geometrically and pool resources by descriptor.",
        ),
        "create_render_pipeline" | "create_compute_pipeline" | "create_shader_module" => (
            "gpu-compile",
            9,
            "Check for compilation during gameplay. Prewarm and cache by shader variant and layout.",
        ),
        "write_buffer"
        | "write_buffer_with"
        | "write_texture"
        | "copy_buffer_to_buffer"
        | "copy_texture_to_buffer" => (
            "gpu-transfer",
            6,
            "Measure transfer count and bytes. Merge adjacent uploads and skip unchanged ranges.",
        ),
        "submit" | "map_async" | "get_mapped_range" | "poll_wait" | "readback" => (
            "gpu-sync",
            7,
            "Check for per-item submits or readback stalls. Batch commands or rotate asynchronous staging buffers.",
        ),
        "single-instance" => (
            "draw",
            6,
            "Check how many times this single-instance indexed draw runs. Test instancing compatible opaque jobs.",
        ),
        "pass.draw"
        | "draw_indexed"
        | "draw_indirect"
        | "draw_indexed_indirect"
        | "dispatch_workgroups"
            if repeat =>
        {
            (
                "draw",
                6,
                "Count commands. Group compatible opaque draws and test instancing or multidraw.",
            )
        }
        "set_pipeline" | "set_bind_group" | "set_vertex_buffer" | "set_index_buffer" if repeat => (
            "gpu-state",
            3,
            "Measure redundant state binds. Cache pass state and preserve transparent ordering.",
        ),
        "skinning_matrices"
        | "skin_matrices"
        | "build_skin_uniform"
        | "alloc_skin_pose"
        | "reserve_skin_pose"
        | "drawing_pose"
        | "world_affine"
        | "world_trs"
        | "posed"
        | "evaluate"
        | "pose"
        | "blend_sparse_morphs"
        | "skinned_corners" => (
            "pose",
            5,
            "Check repeated hierarchy evaluation, palette copies and bounds. Share exact pose work across parts and views.",
        ),
        "lock" | "try_lock" | "recv" | "join" | "block_on" | "sleep" | "thread::spawn"
        | "spawn_blocking" => (
            "sync",
            7,
            "Check blocking on frame and audio threads. Batch work or move it to a persistent worker.",
        ),
        "println!" | "eprintln!" | "dbg!" => (
            "log",
            2,
            "Check warning frequency before rate limiting or buffering diagnostics.",
        ),
        "fs::read" | "fs::write" | "fs::read_to_string" | "File::open" | "File::create" => (
            "io",
            8,
            "Check synchronous I/O or logging. Buffer, rate limit or preload off the critical path.",
        ),
        "from_str" | "from_slice" | "to_string_pretty" | "serialize" | "deserialize" | "decode"
        | "encode"
            if repeat =>
        {
            (
                "codec",
                3,
                "Check repeated encoding or parsing. Cache decoded data or process dirty records only.",
            )
        }
        "sqrt" | "powf" | "powi" | "acos" | "atan2" | "sin" | "cos" | "normalize"
        | "normalized" | "inverse" | "distance"
            if repeat =>
        {
            (
                "math",
                2,
                "Profile inner-loop math. Hoist invariants or compare squared distances where numerically equivalent.",
            )
        }
        "shrink_to_fit" | "shrink_to" => (
            "capacity",
            6,
            "Check whether capacity is regrown every frame. Retain bounded scratch storage.",
        ),
        "par_iter" | "par_iter_mut" | "into_par_iter" if repeat => (
            "nested-tasks",
            5,
            "Check task granularity and nested scheduling. Parallelize the coarsest balanced dimension.",
        ),
        "for" if repeat => (
            "nested",
            2,
            "Check for unbounded all-pairs work. Consider broad-phase culling or a spatial partition.",
        ),
        _ => return None,
    })
}

#[derive(Default)]
struct Function {
    name: String,
    calls: Vec<(String, Span, Option<usize>)>,
    loops: Vec<usize>,
}
impl Function {
    fn call(&mut self, name: String, span: Span) {
        self.calls.push((name, span, self.loops.last().copied()));
    }
    fn repeated(&mut self, span: Span, body: impl FnOnce(&mut Self)) {
        self.loops.push(span.start().line);
        body(self);
        self.loops.pop();
    }
}
impl<'ast> Visit<'ast> for Function {
    fn visit_item_fn(&mut self, _: &syn::ItemFn) {} // separate scope
    fn visit_expr_for_loop(&mut self, e: &syn::ExprForLoop) {
        self.call("for".into(), e.for_token.span);
        self.visit_expr(&e.expr);
        self.repeated(e.for_token.span, |s| s.visit_block(&e.body));
    }
    fn visit_expr_loop(&mut self, e: &syn::ExprLoop) {
        self.repeated(e.loop_token.span, |s| s.visit_block(&e.body));
    }
    fn visit_expr_while(&mut self, e: &syn::ExprWhile) {
        self.call("while".into(), e.while_token.span);
        self.repeated(e.while_token.span, |s| visit::visit_expr_while(s, e));
    }
    fn visit_expr_method_call(&mut self, e: &syn::ExprMethodCall) {
        self.visit_expr(&e.receiver);
        let name = e.method.to_string();
        let iter = matches!(
            name.as_str(),
            "map"
                | "flat_map"
                | "filter"
                | "filter_map"
                | "for_each"
                | "try_for_each"
                | "fold"
                | "try_fold"
                | "reduce"
                | "retain"
                | "retain_mut"
                | "find"
                | "find_map"
                | "any"
                | "all"
                | "position"
                | "sort_by"
                | "sort_by_key"
                | "sort_unstable_by"
                | "sort_unstable_by_key"
                | "map_init"
                | "inspect"
                | "scan"
                | "for_each_init"
        );
        // Skip path/string joins, scalar range membership and tiny fixed trip counts.
        let rx = match &*e.receiver {
            Expr::Paren(p) => &*p.expr,
            other => other,
        };
        let bounded = match rx {
            Expr::Range(r) => {
                name == "contains"
                    || matches!(r.end.as_deref(),Some(Expr::Lit(l)) if matches!(&l.lit,syn::Lit::Int(i) if i.base10_parse::<u64>().is_ok_and(|n|n<=16)))
            }
            Expr::Array(a) => name == "contains" && a.elems.len() <= 16,
            _ => false,
        };
        let queue = match rx {
            Expr::Field(f) => matches!(&f.member,syn::Member::Named(id) if id=="queue"),
            Expr::Path(p) => p.path.is_ident("queue"),
            _ => false,
        };
        if !(bounded || name == "join" && !e.args.is_empty() || name == "submit" && !queue) {
            let name = if name == "draw_indexed"
                && matches!(e.args.last(), Some(Expr::Range(r)) if matches!(r.end.as_deref(),Some(Expr::Lit(l)) if matches!(&l.lit,syn::Lit::Int(i) if i.base10_digits()=="1")))
            {
                "single-instance".to_owned()
            } else if name == "draw"
                && e.args.len() == 2
                && matches!(rx,Expr::Path(p) if p.path.is_ident("pass"))
            {
                "pass.draw".to_owned()
            } else {
                name
            };
            self.call(name, e.method.span());
        }
        for a in &e.args {
            if iter && matches!(a, Expr::Closure(_)) {
                self.repeated(e.method.span(), |s| s.visit_expr(a));
            } else {
                self.visit_expr(a);
            }
        }
    }
    fn visit_expr_call(&mut self, e: &syn::ExprCall) {
        if let Expr::Path(p) = &*e.func {
            let mut parts = p.path.segments.iter().rev();
            if let Some(last) = parts.next() {
                let mut name = last.ident.to_string();
                if let Some(prev) = parts.next()
                    && matches!(
                        name.as_str(),
                        "new"
                            | "with_capacity"
                            | "read"
                            | "write"
                            | "read_to_string"
                            | "open"
                            | "create"
                            | "spawn"
                    )
                {
                    name = format!("{}::{name}", prev.ident);
                }
                if !matches!(
                    name.as_str(),
                    "find" | "position" | "contains" | "any" | "all" | "rfind" | "join"
                ) {
                    self.call(name, last.ident.span());
                }
            }
        }
        visit::visit_expr_call(self, e);
    }
    fn visit_macro(&mut self, m: &syn::Macro) {
        if let Some(p) = m.path.segments.last() {
            self.call(format!("{}!", p.ident), p.ident.span());
        }
    }
}

#[derive(Default)]
struct File(Vec<Function>);
impl File {
    fn body(&mut self, id: &syn::Ident, b: &syn::Block) {
        let mut f = Function {
            name: id.to_string(),
            ..Default::default()
        };
        f.visit_block(b);
        self.0.push(f);
        self.visit_block(b);
    }
}
impl<'a> Visit<'a> for File {
    fn visit_item_fn(&mut self, f: &syn::ItemFn) {
        self.body(&f.sig.ident, &f.block);
    }
    fn visit_impl_item_fn(&mut self, f: &syn::ImplItemFn) {
        self.body(&f.sig.ident, &f.block);
    }
    fn visit_trait_item_fn(&mut self, f: &syn::TraitItemFn) {
        if let Some(b) = &f.default {
            self.body(&f.sig.ident, b);
        }
    }
}

#[cfg(test)]
fn scan(path: &str, source: &str) -> syn::Result<Vec<Finding>> {
    let mut file = File::default();
    file.visit_file(&syn::parse_file(source)?);
    Ok(local(path, &file))
}
fn local(path: &str, file: &File) -> Vec<Finding> {
    let mut callers = BTreeMap::new();
    let mut counts = BTreeMap::new();
    for f in &file.0 {
        *counts.entry(&f.name).or_insert(0) += 1;
        for (call, _, outer) in &f.calls {
            if let Some(line) = outer {
                callers.entry(call).or_insert(*line);
            }
        }
    }
    let mut out = Vec::new();
    let runtime = path.contains("/src/")
        && !path.split('/').any(|x| {
            matches!(
                x,
                "xtask" | "devtools" | "tools" | "app" | "builders" | "tests"
            ) || x.starts_with("build_")
        });
    for f in &file.0 {
        let hot = matches!(
            f.name.split('_').next(),
            Some(
                "tick"
                    | "advance"
                    | "step"
                    | "draw"
                    | "render"
                    | "update"
                    | "pack"
                    | "animate"
                    | "simulate"
                    | "mix"
                    | "evaluate"
                    | "paint"
                    | "solve"
                    | "interpolate"
            )
        ) || f.name.starts_with("build_frame")
            || matches!(
                f.name.as_str(),
                "skin_matrices" | "skinning_matrices" | "world_trs" | "world_affine"
            );
        let caller = callers
            .get(&f.name)
            .copied()
            .filter(|_| counts[&f.name] == 1 && f.name != "new");
        for (name, span, local) in &f.calls {
            let outer = local.or(caller);
            if !hot && outer.is_none() {
                continue;
            }
            if let Some((rule, base, advice)) = classify(name, outer.is_some()) {
                let score = base
                    + u8::from(hot) * 2
                    + u8::from(local.is_some()) * 2
                    + u8::from(runtime) * 3;
                out.push(Finding {
                    line: span.start().line,
                    column: span.start().column + 1,
                    outer,
                    function: f.name.clone(),
                    name: name.clone(),
                    rule,
                    advice,
                    score,
                });
            }
        }
    }
    out
}
fn files(path: &Path, out: &mut Vec<String>) -> std::io::Result<()> {
    if path.is_file() {
        if path.extension().is_none_or(|s| s != "rs" && s != "wgsl") {
            return Ok(());
        }
        out.push(path.to_string_lossy().replace('\\', "/"));
    } else if path.is_dir() {
        for entry in fs::read_dir(path)? {
            let entry = entry?;
            let name = entry.file_name();
            if entry.file_type()?.is_symlink()
                || name.to_string_lossy().starts_with('.')
                || name == "target"
            {
                continue;
            }
            files(&entry.path(), out)?;
        }
    } else {
        return Err(std::io::Error::other(format!(
            "{} is not a Rust file or directory",
            path.display()
        )));
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut paths = Vec::new();
    let mut jsonl = false;
    let mut minimum = 0u8;
    let mut filter = None;
    let mut explicit = false;
    let mut telemetry = None;
    let mut baseline = None;
    let mut only = false;
    let mut inventory_path = None;
    for arg in env::args().skip(1) {
        match arg.as_str() {
            _ if arg.starts_with("--inventory=") => inventory_path = Some(arg[12..].to_owned()),
            "--profile-only" => only = true,
            _ if arg.starts_with("--profile=") => telemetry = Some(arg[10..].to_owned()),
            _ if arg.starts_with("--baseline=") => baseline = Some(arg[11..].to_owned()),
            "--jsonl" => jsonl = true,
            "--help" | "-h" => {
                println!(
                    "perf-lint [--inventory=FILE] [--jsonl] [--min=SCORE] [--rule=NAME] [--profile=FILE [--baseline=FILE] [--profile-only]] [Rust/WGSL files or directories, default crates and xtask]"
                );
                return Ok(());
            }
            _ if arg.starts_with("--min=") => minimum = arg[6..].parse()?,
            _ if arg.starts_with("--rule=") => filter = Some(arg[7..].to_owned()),
            _ => {
                explicit = true;
                files(Path::new(&arg), &mut paths)?;
            }
        }
    }
    let profile = if let Some(path) = telemetry {
        profile::Profile::load(&path, baseline.as_deref())?
    } else if baseline.is_some() || only {
        return Err("supply --profile=FILE".into());
    } else {
        profile::Profile::default()
    };
    if only {
        return if profile.failed {
            Err("performance budget failed".into())
        } else {
            Ok(())
        };
    }
    if !explicit {
        for dir in ["crates", "xtask"] {
            files(Path::new(dir), &mut paths)?;
        }
    }
    if paths.is_empty() {
        return Err("No source files selected".into());
    }
    paths.sort();
    paths.dedup();
    let mut findings = Vec::new();
    let mut totals = BTreeMap::new();
    use rayon::prelude::*;
    let scans = paths
        .par_iter()
        .enumerate()
        .map(|(i, path)| -> Result<_, String> {
            let text = fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
            let mut g = graph::Graph::default();
            let mut hits = vec![];
            let mut skip = None;
            let mut declarations = Vec::new();
            if path.ends_with(".wgsl") {
                match shader::scan_path(path, &text) {
                    Ok(v) => hits = v,
                    Err(e) => skip = Some(e),
                }
            } else {
                let ast = syn::parse_file(&text)
                    .map_err(|e| format!("{path}:{}: {e}", e.span().start().line))?;
                if inventory_path.is_some() {
                    declarations = inventory::items(&ast);
                }
                let mut file = File::default();
                file.visit_file(&ast);
                hits = local(path, &file);
                hits.extend(engine::inspect(path, &ast));
                g.add(i, &file);
            }
            Ok((text, hits, g, skip, declarations))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut graph = graph::Graph::default();
    let mut results = Vec::new();
    let mut skipped = 0;
    use std::io::Write;
    let mut output = inventory_path
        .map(fs::File::create)
        .transpose()?
        .map(std::io::BufWriter::new);
    for (i, (src, hits, g, skip, declarations)) in scans.into_iter().enumerate() {
        if let Some(out) = &mut output {
            writeln!(
                out,
                "{}",
                json!({"path":paths[i],"error":skip,"items":declarations})
            )?;
        }
        if let Some(reason) = skip {
            skipped += 1;
            eprintln!("unlinked WGSL {}: {reason}", paths[i]);
        }
        graph.merge(g);
        results.push((src, hits));
    }
    if let Some(out) = output {
        out.into_inner()?;
    }
    for (i, f) in graph.report(&paths) {
        results[i].1.push(f);
    }
    for (path, (text, hits)) in paths.iter().zip(results) {
        let lines: Vec<_> = text.lines().collect();
        for mut f in hits {
            f.score = f.score.saturating_add(profile.boost(path, &f));
            if f.score < minimum || filter.as_ref().is_some_and(|r| r != f.rule) {
                continue;
            }
            *totals.entry(f.rule).or_insert(0) += 1;
            let context = lines
                .get(f.line.saturating_sub(1))
                .copied()
                .unwrap_or("")
                .trim()
                .chars()
                .take(160)
                .collect::<String>();
            findings.push((path, f, context));
        }
    }
    findings.sort_by_key(|(_, f, _)| std::cmp::Reverse(f.score));
    eprintln!(
        "{} source files ({skipped} unlinked shaders), {} candidates. By rule: {totals:?}",
        paths.len(),
        findings.len()
    );
    for (path, f, source) in findings {
        if jsonl {
            println!(
                "{}",
                json!({"path":path,"line":f.line,"column":f.column,"function":f.function,"operation":f.name,"repeat_line":f.outer,"score":f.score,"rule":f.rule,"source":source,"advice":f.advice,"profile_bonus":profile.boost(path,&f)})
            );
        } else {
            println!(
                "{path}:{}:{} [{} {}] {} in {} (repeat line {:?})\n  {source}\n  {}",
                f.line, f.column, f.score, f.rule, f.name, f.function, f.outer, f.advice
            );
        }
    }
    if skipped > 0 {
        return Err("incomplete WGSL analysis".into());
    }
    if profile.failed {
        return Err("performance budget failed".into());
    }
    Ok(())
}
