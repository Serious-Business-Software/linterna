//! High-cost combinations. These heuristics inspect syntax, not runtime paths.
//! "Before" means source order in a loop, not dominance. Matching expressions
//! can refer to mutated data. Cache, LOD and dirty checks in helpers are invisible.
mod targets;
use super::Finding;
use proc_macro2::Span;
use quote::ToTokens;
use std::collections::HashSet;
use syn::{
    Expr,
    spanned::Spanned,
    visit::{self, Visit},
};

pub(super) fn inspect(path: &str, file: &syn::File) -> Vec<Finding> {
    let mut scan = Engine {
        path,
        ..Default::default()
    };
    scan.visit_file(file);
    scan.out
}

fn tokens(e: &impl ToTokens) -> String {
    e.to_token_stream().to_string()
}
fn has(text: &str, words: &[&str]) -> bool {
    text.split(|c: char| !c.is_alphanumeric())
        .any(|w| words.contains(&w))
}
fn int(expr: &Expr) -> Option<usize> {
    if let Expr::Lit(e) = expr
        && let syn::Lit::Int(i) = &e.lit
    {
        i.base10_parse().ok()
    } else {
        None
    }
}
fn single(expr: &Expr) -> bool {
    matches!(expr,Expr::Range(r) if matches!(r.limits,syn::RangeLimits::HalfOpen(_)) && r.start.as_deref().and_then(int)==Some(0) && r.end.as_deref().and_then(int)==Some(1))
}
fn collection(e: &Expr) -> bool {
    matches!(e,Expr::MethodCall(m) if m.method=="to_vec" || m.method=="collect" && m.turbofish.as_ref().is_some_and(|t|has(&tokens(t),&["Vec","HashSet","HashMap","BTreeMap","BTreeSet"])))
}

// Match repeated dimensions, not arbitrary products such as width * height.
fn square(e: &Expr) -> bool {
    let same = |a: &Expr, b: &Expr| !matches!(a, Expr::Lit(_)) && tokens(a) == tokens(b);
    match e {
        Expr::Binary(b) if matches!(b.op, syn::BinOp::Mul(_)) => same(&b.left, &b.right),
        Expr::MethodCall(m) if m.method == "saturating_mul" => {
            m.args.first().is_some_and(|arg| same(&m.receiver, arg))
        }
        Expr::Paren(p) => square(&p.expr),
        _ => false,
    }
}

fn repeated_vec(m: &syn::Macro) -> Option<syn::ExprRepeat> {
    if !m.path.is_ident("vec") {
        return None;
    }
    let body = &m.tokens;
    syn::parse2(quote::quote!([#body])).ok()
}

fn literal_bytes(e: &Expr) -> Option<usize> {
    match e {
        Expr::Lit(l) => match &l.lit {
            syn::Lit::Int(i) => Some(match i.suffix() {
                "i128" | "u128" => 16,
                "i64" | "u64" => 8,
                "i32" | "u32" => 4,
                "i16" | "u16" => 2,
                _ => 1, // Lower bound when type inference decides the width.
            }),
            syn::Lit::Byte(_) | syn::Lit::Bool(_) => Some(1),
            _ => None,
        },
        Expr::Repeat(r) => int(&r.len)?.checked_mul(literal_bytes(&r.expr)?),
        _ => None,
    }
}

impl Engine<'_> {
    fn check_size(&mut self, e: &Expr) {
        if square(e) {
            self.report(e.span(),"square capacity","quadratic-storage",8,
                "Storage scales with the square of a dimension. Check realistic maximums, sparse rows or a rolling buffer.");
        }
    }

    fn memory_method(&mut self, e: &syn::ExprMethodCall) {
        let name = e.method.to_string();
        let span = e.method.span();
        let repeated = !self.loops.is_empty();
        let rx = &*e.receiver;
        let collection = || {
            if let Expr::Index(i) = rx {
                return matches!(&*i.index, Expr::Range(_));
            }
            has(
                &tokens(rx),
                &[
                    "queue", "rows", "samples", "history", "buffer", "tiles", "frames", "items",
                    "values", "lines", "pixels",
                ],
            )
        };
        let scan = || {
            matches!(rx, Expr::MethodCall(m) if matches!(
            m.method.to_string().as_str(), "values" | "keys" | "filter" | "filter_map" | "chars" | "lines"))
        };
        let embedded = || matches!(rx, Expr::Macro(m) if m.mac.path.is_ident("include_bytes") || m.mac.path.is_ident("include_str"));
        match name.as_str() {
            "read_to_end" | "read_to_string" => self.report(span, &name, "whole-file", 4,
                "Check the largest input and peak overlap with decoded data. Stream or bound reads where possible."),
            "resize" | "resize_with" | "reserve" | "try_reserve" | "reserve_exact" | "try_reserve_exact" => {
                if let Some(size) = e.args.first() {
                    self.check_size(size);
                }
                if repeated && name.ends_with("_exact") {
                    self.report(span, &name, "exact-growth", 6,
                        "Repeated exact capacity requests can copy a growing buffer. Reserve a bound once or grow geometrically.");
                }
            }
            "shrink_to_fit" | "shrink_to" if repeated || self.hot => self.report(span, &name, "shrink-loop", 6,
                "Shrinking scratch storage in a frame loop can force new allocations next frame. Trim at phase changes."),
            // Require a collection-shaped receiver to reduce false positives on integer bit rotations.
            "rotate_left" | "rotate_right" if repeated && e.args.first().and_then(int) != Some(0) && collection() =>
                self.report(span, &name, "rotate-loop", 5,
                    "If this moves a whole slice each iteration, use a ring index or a deque and preserve traversal order."),
            "nth" | "nth_back" if repeated && scan() && e.args.first().is_some_and(|a| int(a).is_none()) =>
                self.report(span, &name, "indexed-scan", 7,
                    "Restarting this iterator for each index can be quadratic. Advance one cursor or index once."),
            "to_vec" | "to_owned" | "to_string" if embedded() =>
                self.report(span, &name, "embedded-copy", 6,
                    "Embedded data is already in the binary. Borrow the static bytes or text if mutation is unnecessary."),
            _ => {}
        }
    }
}
#[derive(Default)]
struct Repeat {
    line: usize,
    header: String,
    variable: String,
    visible: bool,
    prepare: Option<(Span, String)>,
    state: bool,
    parallel: bool,
    lod: bool,
    cache: bool,
    reported: HashSet<&'static str>,
}

#[derive(Default)]
struct Engine<'a> {
    path: &'a str,
    function: String,
    out: Vec<Finding>,
    loops: Vec<Repeat>,
    hot: bool,
    dirty: bool,
    readback: bool,
    seen: HashSet<String>,
    large: HashSet<String>,
}

impl Engine<'_> {
    fn report(
        &mut self,
        span: Span,
        name: &str,
        rule: &'static str,
        base: u8,
        advice: &'static str,
    ) {
        if let Some(scope) = self.loops.last_mut()
            && !scope.reported.insert(rule)
        {
            return;
        }
        let pos = span.start();
        let score = base
            + 2 * u8::from(self.hot)
            + 2 * u8::from(!self.loops.is_empty())
            + 3 * u8::from(self.path.contains("/src/") && !self.path.contains("/tests/"));
        self.out.push(Finding {
            line: pos.line,
            column: pos.column + 1,
            outer: self.loops.last().map(|l| l.line),
            function: self.function.clone(),
            name: name.to_owned(),
            rule,
            score,
            advice,
        });
    }
    fn body(&mut self, sig: &syn::Signature, b: &syn::Block) {
        let function = sig.ident.to_string();
        let hot = has(
            &function,
            &[
                "tick",
                "advance",
                "step",
                "draw",
                "render",
                "update",
                "pack",
                "animate",
                "simulate",
                "mix",
                "solve",
                "frame",
                "sync",
                "upload",
                "evaluate",
                "interpolate",
                "skin",
            ],
        );
        let mut scope = Engine {
            path: self.path,
            function,
            hot,
            ..Default::default()
        };
        for arg in &sig.inputs {
            if let syn::FnArg::Typed(t) = arg
                && let syn::Pat::Ident(p) = &*t.pat
            {
                scope.track_large(&p.ident, &t.ty);
            }
        }
        scope.target_function(sig, b);
        scope.visit_block(b);
        self.out.extend(scope.out);
    }
    fn track_large(&mut self, id: &syn::Ident, ty: &syn::Type) {
        if matches!(ty,syn::Type::Array(a) if int(&a.len).is_some_and(|n|n>=256))
            || matches!(ty,syn::Type::Path(p) if p.path.segments.last().is_some_and(|s|s.ident=="SkinUniform3d" || s.ident=="DrawUniform3d"))
        {
            self.large.insert(id.to_string());
        }
    }
    fn repeat(
        &mut self,
        span: Span,
        header: String,
        variable: String,
        body: impl FnOnce(&mut Self),
    ) {
        let parallel = header.contains("par_iter") || header.contains("par_chunks");
        self.loops.push(Repeat {
            line: span.start().line,
            header,
            variable,
            parallel,
            ..Default::default()
        });
        body(self);
        self.loops.pop();
    }
    fn operation(
        &mut self,
        id: &syn::Ident,
        rx: &str,
        args: &syn::punctuated::Punctuated<Expr, syn::Token![,]>,
    ) {
        let name = id.to_string();
        let n = name.as_str();
        let span = id.span();
        let repeated = !self.loops.is_empty();
        let head = |s: &str| self.loops.iter().any(|l| has(&l.header, &[s]));
        let parts = head("parts") || head("submeshes") || head("materials") || head("attachments");
        let views = head("passes") || head("views") || head("cameras") || head("cascades");
        let pose = matches!(
            n,
            "evaluate_pose"
                | "skin_matrices"
                | "skinning_matrices"
                | "skin_vertices"
                | "build_skin_uniform"
                | "ensure_posed"
                | "skinned_corners"
                | "pose"
                | "evaluate"
                | "blend_sparse_morphs"
        ) || n == "prepare" && has(rx, &["batch", "skin", "skins"]);
        if matches!(
            n,
            "is_dirty" | "changed" | "has_changed" | "needs_update" | "needs_upload"
        ) {
            self.dirty = true;
        }
        if matches!(
            n,
            "copy_texture_to_buffer" | "copy_buffer_to_buffer" | "map_async"
        ) {
            self.readback = true;
        }
        if self.readback
            && matches!(
                n,
                "poll_wait" | "get_mapped_range" | "block_on" | "recv" | "readback" | "poll"
            )
            && (n != "poll" || tokens(args).contains("Wait"))
        {
            self.report(span,n,"gpu-roundtrip",9,"Check GPU readback latency and waits. Rotate staging buffers or consume results a frame later.");
            self.readback = false;
        }
        if !(self.hot || repeated) {
            return;
        }
        if let Some(l) = self.loops.last_mut() {
            if matches!(
                n,
                "sees"
                    | "shows"
                    | "is_visible"
                    | "visible"
                    | "intersects_frustum"
                    | "in_frustum"
                    | "cull"
                    | "is_culled"
            ) {
                l.visible = true;
                if let Some((at, cost)) = l.prepare.take() {
                    self.report(at,&cost,"late-culling",9,"Costly preparation precedes visibility. Test conservative coarse bounds before posing, retaining shadow casters and exact posed bounds.");
                }
            } else if !l.visible
                && (pose
                    || matches!(
                        n,
                        "upload_mesh" | "upload_model" | "ensure_model" | "generate_mesh"
                    ))
            {
                l.prepare.get_or_insert((span, name.clone()));
            }
        }
        if let Some(l) = self.loops.last_mut() {
            if n.contains("lod") || n == "detail" || n == "pick" && rx.contains("lod") {
                l.lod = true;
            }
            if matches!(n, "set_pipeline" | "set_bind_group") {
                l.state = true;
            }
            if n == "entry"
                || matches!(n, "get" | "contains_key")
                    && has(rx, &["cache", "palettes", "poses", "skins"])
            {
                l.cache = true;
            }
        }
        if repeated && n == "draw_indexed" && args.len() == 3 && args.last().is_some_and(single) {
            if self.loops.iter().any(|l| l.state) {
                self.report(span,n,"batch-break",8,"Per-item pipeline or bind-group changes accompany single-instance draws. Count compatible opaque runs and preserve blend order.");
            }
            if !self.loops.iter().any(|l| l.lod)
                && has(
                    &tokens(&args[0]),
                    &["mesh", "part", "model", "submesh", "sm"],
                )
                && tokens(&args[0]).contains("index_count")
            {
                self.report(span,n,"missing-lod",6,"This loop submits the full mesh index range. Check upstream detail selection and test screen-space LOD for distant meshes.");
            }
        }
        if pose || matches!(n, "alloc_skin_pose" | "push_skin_pose" | "upload_palette") {
            let key = format!("{rx}.{n}({})", tokens(args));
            let duplicate = !self.seen.insert(key);
            let cached = self.loops.iter().any(|l| l.cache);
            if !cached
                && (parts || duplicate)
                && matches!(
                    n,
                    "alloc_skin_pose" | "push_skin_pose" | "upload_palette" | "build_skin_uniform"
                )
            {
                self.report(span,n,"duplicate-palette",7,"Check identical palettes across parts. Reuse only when joint remap, source pose and interpolation agree.");
            }
            if pose
                && !cached
                && (parts || duplicate)
                && !matches!(n, "prepare" | "build_skin_uniform")
            {
                self.report(span,n,"redundant-skinning",8,"Check repeated pose evaluation for one actor. Share finalized matrices across attachments until transforms change.");
            }
            if views && !cached && pose {
                self.report(span,n,"multipass-duplication",7,"Profile pose work across cameras or passes. Share view-independent results while keeping culling and LOD per view.");
            }
        }
        if repeated
            && matches!(
                n,
                "world_trs"
                    | "world_affine"
                    | "world_transform"
                    | "global_transform"
                    | "get_world_matrix"
            )
        {
            self.report(span,n,"hierarchy-rewalk",7,"Check ancestor walks per bone. Cache world transforms per finalized pose when queries are dense.");
        }
        if repeated
            && matches!(
                n,
                "inverse"
                    | "transpose"
                    | "to_matrix"
                    | "view_matrix"
                    | "projection_matrix"
                    | "view_projection"
                    | "normalize"
                    | "normalized"
                    | "sin"
                    | "cos"
            )
            && args.is_empty()
            && !rx.is_empty()
            && rx
                .split_whitespace()
                .all(|w| w == "." || w.chars().all(|c| c.is_alphanumeric() || c == '_'))
            && self.loops.last().is_some_and(|l| {
                !l.variable.is_empty()
                    && !rx
                        .split_whitespace()
                        .any(|w| l.variable.split_whitespace().any(|v| v == w))
            })
        {
            self.report(span,n,"invariant-work",5,"Receiver does not reference the loop binding. Check for mutation or shadowing before hoisting this computation.");
        }
        if n == "write_buffer" && args.len() == 3 && int(&args[1]) == Some(0) {
            let data = tokens(&args[2]);
            if !data.contains('[')
                && !data.contains("bytes_of")
                && (data.contains("cast_slice")
                    || has(
                        &data,
                        &[
                            "vertices",
                            "indices",
                            "bones",
                            "skins",
                            "instances",
                            "pixels",
                            "matrices",
                            "transforms",
                        ],
                    ))
            {
                self.report(span,n,"oversized-upload",6,"A whole slice is uploaded at offset zero. Measure bytes and dirty coverage before splitting changed ranges.");
                if !self.dirty && !has(&data, &["dirty", "changed", "delta"]) {
                    self.report(span,n,"missing-dirty-check",5,"No local change check seen before bulk upload. Check caller guards and skip unchanged data when profitable.");
                }
            }
        }
        if repeated && matches!(n, "clone" | "to_owned") && self.large.contains(rx) {
            self.report(span,n,"large-value-copy",6,"A large array or uniform is cloned inside repetition. Check ownership and borrow immutable storage where possible.");
        }
        if matches!(n, "clear" | "shrink_to_fit" | "reset" | "invalidate_all")
            && has(rx, &["cache", "caches", "pool", "atlas"])
        {
            self.report(span,n,"cache-thrashing",6,"Check whether resetting this cache discards reusable entries every frame. Measure hit rates before changing eviction.");
        }
        if repeated
            && matches!(
                n,
                "par_iter" | "par_iter_mut" | "into_par_iter" | "par_chunks" | "par_chunks_mut"
            )
            && self.loops.iter().any(|l| l.parallel)
        {
            self.report(span,n,"parallel-overhead",6,"Nested parallel traversal may create tiny tasks. Compare sequential inner work and chunked outer scheduling.");
        }
        if self.loops.iter().any(|l| l.parallel)
            && matches!(n, "fetch_add" | "fetch_sub" | "fetch_or" | "store" | "swap")
            && rx.contains('[')
        {
            self.report(span,n,"false-sharing",6,"Parallel writes to indexed atomics may share cache lines. Verify index spacing and compare padded or thread-local counters.");
        }
    }
}

// Restrict this extra traversal to sort callbacks. A key computed by
// sort_by_cached_key is already evaluated at most once per element.
#[derive(Default)]
struct ComparisonCost(bool);

impl<'ast> Visit<'ast> for ComparisonCost {
    fn visit_expr_method_call(&mut self, call: &syn::ExprMethodCall) {
        if matches!(
            call.method.to_string().as_str(),
            "position"
                | "rposition"
                | "find"
                | "find_map"
                | "sum"
                | "product"
                | "fold"
                | "reduce"
                | "collect"
                | "to_lowercase"
                | "to_uppercase"
                | "to_ascii_lowercase"
                | "to_ascii_uppercase"
                | "to_string"
                | "to_vec"
        ) {
            self.0 = true;
        } else {
            visit::visit_expr_method_call(self, call);
        }
    }
}

// Normalize direct table iterators only. An indexed bucket, range or
// prefiltered candidate list does not imply a full table traversal.
fn collider_table(header: &str) -> Option<&str> {
    let path = header.strip_prefix("& ").unwrap_or(header);
    let path = [
        " . iter ()",
        " . iter_mut ()",
        " . values ()",
        " . values_mut ()",
    ]
    .into_iter()
    .find_map(|suffix| path.strip_suffix(suffix))
    .unwrap_or(path);
    (path == "colliders" || path.ends_with(" . colliders")).then_some(path)
}

fn comparison_sort(name: &str) -> bool {
    matches!(
        name,
        "sort_by" | "sort_by_key" | "sort_unstable_by" | "sort_unstable_by_key"
    )
}

impl<'a> Visit<'a> for Engine<'_> {
    fn visit_item_fn(&mut self, f: &syn::ItemFn) {
        let start = self.out.len();
        self.body(&f.sig, &f.block);
        // Inline reference implementations often retain expensive math on
        // purpose. Keep them discoverable without outranking release code.
        if f.attrs.iter().any(|attr| attr.path().is_ident("test")) {
            for hit in &mut self.out[start..] {
                hit.score = hit.score.saturating_sub(6);
            }
        }
    }
    fn visit_impl_item_fn(&mut self, f: &syn::ImplItemFn) {
        self.body(&f.sig, &f.block);
    }
    fn visit_trait_item_fn(&mut self, f: &syn::TraitItemFn) {
        if let Some(b) = &f.default {
            self.body(&f.sig, b);
        }
    }
    fn visit_macro(&mut self, m: &syn::Macro) {
        if m.path.is_ident("format") || m.path.is_ident("vec") && !m.tokens.is_empty() {
            self.target_alloc(m.span(), "format/vec");
        }
        if let Some(r) = repeated_vec(m) {
            self.check_size(&r.len);
            if matches!(&*r.expr,Expr::Macro(inner) if repeated_vec(&inner.mac).is_some_and(|row| int(&row.len)!=Some(0)))
                && int(&r.len).is_none_or(|n| n >= 2)
            {
                self.report(m.span(),"vec!","row-allocations",6,
                    "Cloning a populated vector per row allocates separate backing stores. Consider one contiguous grid.");
            }
        }
        if (m.path.is_ident("include_bytes") || m.path.is_ident("include_str"))
            && let Ok(lit) = m.parse_body::<syn::LitStr>()
            && let Some(dir) = std::path::Path::new(self.path).parent()
            && let Ok(file) = dir.join(lit.value()).canonicalize()
            && std::env::current_dir().is_ok_and(|root| file.starts_with(root))
            && let Ok(meta) = file.metadata()
            && meta.is_file()
            && meta.len() >= 65536
        {
            self.report(m.span(),&format!("{} embedded bytes",meta.len()),"large-embed",7,
                "Check the linked size on target. Consider asset compression or loading by level, accounting for decode memory.");
        }
        visit::visit_macro(self, m);
    }
    fn visit_local(&mut self, l: &syn::Local) {
        self.target_local(l);
        if let syn::Pat::Type(t) = &l.pat
            && let syn::Pat::Ident(p) = &*t.pat
        {
            self.track_large(&p.ident, &t.ty);
        }
        if let syn::Pat::Ident(p) = &l.pat
            && let Some(init) = &l.init
            && let Expr::Repeat(r) = &*init.expr
            && int(&r.len).is_some_and(|n| n >= 256)
        {
            self.large.insert(p.ident.to_string());
        }
        if let Some(init) = &l.init
            && let Some(bytes) = literal_bytes(&init.expr)
            && bytes >= 16384
        {
            self.report(init.expr.span(),&format!("{bytes}+ bytes"),"large-local",7,
            "Large inline array may stress a handheld stack. Measure stack high water and consider a reusable buffer.");
        }
        visit::visit_local(self, l);
    }
    fn visit_expr_if(&mut self, e: &syn::ExprIf) {
        if has(
            &tokens(&e.cond),
            &[
                "dirty",
                "changed",
                "epoch",
                "generation",
                "revision",
                "version",
                "modified",
            ],
        ) {
            self.dirty = true;
        }
        visit::visit_expr_if(self, e);
    }
    fn visit_expr_for_loop(&mut self, e: &syn::ExprForLoop) {
        let header = tokens(&e.expr);
        if matches!(&*e.expr, Expr::Range(_)) && has(&header, &["iterations"]) {
            let body = tokens(&e.body);
            if (body.contains("solve_manifold (") || body.contains("solve_joint ("))
                && !has(&body, &["changed", "converged", "break"])
            {
                self.report(e.for_token.span,"iterations","fixed-solver-passes",10,
                    "Check if independent islands can skip later passes after every impulse delta is exactly zero. Preserve joint coupling and row statistics.");
            }
        }
        if header.starts_with("axes (")
            && header.contains("chain (axes (")
            && tokens(&e.body).contains("project (")
        {
            self.report(e.for_token.span,"axes","shape-projections",8,
                "Two edge sets are projected per pair. Profile canonical boxes for a signed-gap path preserving separation, face ties and clipping order.");
        }
        if let Some(table) = collider_table(&header) {
            if self
                .loops
                .iter()
                .any(|outer| collider_table(&outer.header) == Some(table))
            {
                self.report(e.for_token.span,"colliders","collider-rescan",10,
                    "The same collider table is traversed inside itself. Measure scaling with no nearby objects. Use broad-phase candidates or partition by shape and owner.");
            }
            for stmt in &e.body.stmts {
                let syn::Stmt::Expr(Expr::If(branch), _) = stmt else {
                    continue;
                };
                if let Expr::Binary(test) = &*branch.cond
                    && matches!(test.op, syn::BinOp::Ne(_))
                    && matches!(branch.then_branch.stmts.first(), Some(syn::Stmt::Expr(Expr::Continue(_),_)))
                    && [&*test.left, &*test.right].iter().any(|expr|
                        matches!(expr, Expr::Field(f) if matches!(&f.member, syn::Member::Named(id) if id=="body" || id=="owner")
                            && has(&tokens(&e.pat), &[&tokens(&f.base)])))
                {
                    self.report(test.span(),"colliders","collider-owner-scan",9,
                        "Scanning every collider to find one body's shapes can become quadratic across movers. Index by body or skip the pass when no target shape exists.");
                    break;
                }
            }
        }
        self.visit_expr(&e.expr);
        if collection(&e.expr) {
            self.report(e.expr.span(),"for","temporary-collection",6,"An eager collection is consumed directly by a loop. Check borrowing requirements and iterate the source when possible.");
        }
        self.repeat(e.for_token.span, header, tokens(&e.pat), |s| {
            s.visit_block(&e.body)
        });
    }
    fn visit_expr_while(&mut self, e: &syn::ExprWhile) {
        self.repeat(e.while_token.span, tokens(&e.cond), String::new(), |s| {
            visit::visit_expr_while(s, e)
        });
    }
    fn visit_expr_loop(&mut self, e: &syn::ExprLoop) {
        self.repeat(e.loop_token.span, String::new(), String::new(), |s| {
            s.visit_block(&e.body)
        });
    }
    fn visit_block(&mut self, block: &syn::Block) {
        for pair in block.stmts.windows(2) {
            if let [
                syn::Stmt::Expr(Expr::MethodCall(sort), _),
                syn::Stmt::Expr(Expr::MethodCall(limit), _),
            ] = pair
                && limit.method == "truncate"
                && !matches!(limit.args.first(), Some(size) if int(size) == Some(0))
                && (sort.method == "sort"
                    || sort.method == "sort_unstable"
                    || sort.method == "sort_by_cached_key"
                    || comparison_sort(&sort.method.to_string()))
                && matches!(&*sort.receiver, Expr::Path(_) | Expr::Field(_))
                && tokens(&sort.receiver) == tokens(&limit.receiver)
            {
                self.report(sort.method.span(), &sort.method.to_string(), "sort-truncate", 8,
                    "Only a prefix survives. For large N and small K, benchmark partial selection then sorting K, or a bounded heap. Preserve stable ties at the cutoff.");
            }
        }
        visit::visit_block(self, block);
    }

    fn visit_expr_assign(&mut self, e: &syn::ExprAssign) {
        if let Expr::Field(field) = &*e.left
            && matches!(&field.member,syn::Member::Named(name) if name=="contact_warm")
            && let Expr::MethodCall(call) = &*e.right
            && call.method == "collect"
        {
            self.report(call.method.span(),"collect","warm-map-rebuild",8,
                "Recollecting contact impulses can rebuild a tree every step. Compare ordered pair and feature keys before reusing storage. Equal counts alone are insufficient.");
        }
        visit::visit_expr_assign(self, e);
    }

    fn visit_expr_method_call(&mut self, e: &syn::ExprMethodCall) {
        self.memory_method(e);
        if e.method == "push"
            && self.loops.len() >= 2
            && let Expr::MethodCall(default) = &*e.receiver
            && (default.method == "or_default" || default.method == "or_insert_with")
            && let Expr::MethodCall(entry) = &*default.receiver
            && entry.method == "entry"
        {
            self.report(e.method.span(), "entry.push", "bucket-growth", 7,
                "Nested bucket insertion can allocate per occupied cell. Measure shuffled and clustered inputs. Consider a bounded sweep, contiguous ranges or reusable buckets.");
        }
        if e.method == "clone"
            && self.hot
            && let Expr::Field(f) = &*e.receiver
            && matches!(&f.member, syn::Member::Named(k) if matches!(k.to_string().as_str(),
                "bodies" | "colliders" | "topology" | "contact_warm" | "joint_warm"))
        {
            self.report(e.method.span(),"clone","solver-state-copy",7,
                "Check state copied every tick. Stage only mutable rows or prove an infallible path. Preserve rollback and checkpoint bytes on errors.");
        }
        if e.method == "min"
            && has(
                &self.function,
                &["flight", "predict", "prediction", "sweep", "cache"],
            )
            && matches!(e.args.first(), Some(Expr::Path(p)) if has(&tokens(p), &["HORIZON","TTL","INTERVAL"]))
        {
            self.report(e.method.span(),"min","prediction-cap",6,
                "A fixed prediction cap can synchronize refresh spikes. Measure p99 and max across several refreshes and consider conservative expiry from motion or invalidation events.");
        }
        let name = e.method.to_string();
        if comparison_sort(&name)
            && let Some(Expr::Closure(callback)) = e.args.first()
        {
            let mut cost = ComparisonCost::default();
            cost.visit_expr(&callback.body);
            if cost.0 {
                self.report(e.method.span(), &e.method.to_string(), "comparison-work", 8,
                    "A comparison can repeat scans or allocations O(N log N) times. Precompute keys or an index and measure scratch bytes and tie behavior.");
            }
        }
        self.visit_expr(&e.receiver);
        let rx = tokens(&e.receiver);
        self.target_method(e, &name, &rx);
        match name.as_str() {
            "islands"
                if has(&self.function, &["solve", "step"])
                    && has(&tokens(&e.args), &["manifolds", "contacts"]) =>
            {
                self.report(e.method.span(),&name,"contact-island-build",9,
                    "Check how many dynamic bodies actually interact. Independent movers on static supports can skip graph construction after proving candidate ownership, sleep and joint conditions.");
            }
            "get" | "contains_key"
                if rx.ends_with(". contact_warm")
                    && (!self.loops.is_empty() || has(&self.function, &["manifolds"])) =>
            {
                self.report(e.method.span(),&name,"warm-point-lookup",8,
                    "Per-point warm lookups multiply tree walks. For contacts already sorted by pair and feature, try a single merge and retain whole-face invalidation.");
            }
            "retain" | "filter" if has(&rx, &["colliders", "joints"]) => {
                if let Some(Expr::Closure(c)) = e.args.first() {
                    let pred = tokens(&c.body);
                    if name == "retain"
                        && (pred.contains(". body !=") || pred.contains(". bodies . contains ("))
                    {
                        self.report(e.method.span(), &name, "owner-retain",9,
                            "Each removal can scan all owned records. Batch by owner and recheck live IDs for replacement commands.");
                    } else if name == "filter" && pred.contains(". body ==") {
                        self.report(e.method.span(), &name, "owner-filter",8,
                            "Profile this owner lookup across a command batch. Index shapes by owner or reject empty wake sets before traversal.");
                    }
                }
            }
            "entry"
                if rx.ends_with(". bodies")
                    && self
                        .loops
                        .iter()
                        .any(|l| l.header.contains("topology . bodies")) =>
            {
                self.report(e.method.span(), &name, "body-reconcile",9,
                    "Revisiting every body for sparse commands can dominate updates. Reconcile changed IDs against final membership, including reinsertion.");
            }
            "scale"
                if rx.ends_with("config . gravity")
                    && self.loops.iter().any(|l| has(&l.header, &["bodies"]))
                    && matches!(e.args.first(), Some(Expr::Path(p)) if p.path.is_ident("dt")) =>
            {
                self.report(e.method.span(), &name, "uniform-gravity",6,
                    "Check generated code for repeated gravity scaling. Share a fixed step delta only when dt and gravity stay constant.");
            }
            "effective_mass"
                if has(&self.function, &["solve"])
                    && e.args.iter().any(|a| tokens(a).contains("manifold .")) =>
            {
                self.report(e.method.span(), &name, "contact-mass",7,
                    "Profile mass recomputation across velocity passes. Reuse only while poses, inertia, axes and contact points are unchanged.");
            }
            _ => {}
        }
        if matches!(
            name.as_str(),
            "iter" | "iter_mut" | "into_iter" | "len" | "is_empty" | "first" | "last" | "contains"
        ) && collection(&e.receiver)
        {
            self.report(e.method.span(),&name,"temporary-collection",6,"Collection feeds one immediate consumer. Check streaming the source or using a direct iterator reduction.");
        }
        self.operation(&e.method, &rx, &e.args);
        let start = self.out.len();
        for arg in &e.args {
            if let Expr::Closure(c) = arg
                && matches!(
                    name.as_str(),
                    "for_each"
                        | "map"
                        | "flat_map"
                        | "filter_map"
                        | "fold"
                        | "try_for_each"
                        | "for_each_init"
                        | "map_init"
                        | "retain"
                )
            {
                self.repeat(e.method.span(), rx.clone(), tokens(&c.inputs), |s| {
                    s.visit_expr(&c.body)
                });
            } else {
                self.visit_expr(arg);
            }
        }
        if e.method == "log" {
            for hit in &mut self.out[start..] {
                if hit.rule == "frame-heap" {
                    hit.score = hit.score.saturating_sub(5);
                }
            }
        }
    }
    fn visit_expr_call(&mut self, e: &syn::ExprCall) {
        if let Expr::Path(p) = &*e.func
            && let Some(seg) = p.path.segments.last()
        {
            self.target_call(&p.path, seg, e.args.len());
            if seg.ident == "touching_pairs"
                && has(&tokens(&e.args), &["warm"])
                && has(&self.function, &["step", "contact"])
            {
                self.report(seg.ident.span(),"touching_pairs","contact-edge-sets",7,
                    "Materializing sets before and after a tick can dominate stable contacts. Check for unchanged sorted pairs while consuming warm rows and preserve edge order on changes.");
            }
            if (seg.ident == "new" || seg.ident == "default")
                && p.path.segments.iter().rev().nth(1).is_some_and(|t| {
                    matches!(
                        t.ident.to_string().as_str(),
                        "BroadPhase" | "BroadPhase3d" | "SpatialIndex" | "DynamicTree"
                    )
                })
                && (self.hot
                    || has(
                        &self.function,
                        &["manifolds", "contacts", "pairs", "collide", "query", "cast"],
                    ))
            {
                self.report(seg.ident.span(),"new","spatial-rebuild",8,
                    "Check whether this rebuilds the spatial index on each solve or query. Reuse bounds until movement, topology edits or restore invalidate them.");
            }
            if seg.ident == "with_capacity"
                && let Some(n) = e.args.first()
            {
                self.check_size(n);
            }
            if matches!(seg.ident.to_string().as_str(), "read" | "read_to_string")
                && p.path
                    .segments
                    .iter()
                    .rev()
                    .nth(1)
                    .is_some_and(|s| s.ident == "fs")
            {
                self.report(seg.ident.span(),"fs read","whole-file",4,"Check the largest input and peak overlap with decoded data. Stream or bound reads where possible.");
            }
            self.operation(&seg.ident, "", &e.args);
        }
        visit::visit_expr_call(self, e);
    }
    fn visit_expr_index(&mut self, e: &syn::ExprIndex) {
        if !self.loops.is_empty()
            && matches!(&*e.index, Expr::Index(_))
            && has(
                &tokens(&e.expr),
                &[
                    "vertices",
                    "positions",
                    "bones",
                    "transforms",
                    "particles",
                    "entities",
                    "components",
                    "matrices",
                ],
            )
        {
            self.report(e.span(),"indirect index","data-locality",5,"Indirect access to engine arrays can scatter memory reads. Profile cache misses and consider compacting or reordering indices.");
        }
        visit::visit_expr_index(self, e);
    }
    fn visit_expr_cast(&mut self, e: &syn::ExprCast) {
        if let Expr::Cast(inner) = &*e.expr
            && !self.loops.is_empty()
            && tokens(&e.ty) == "f32"
            && tokens(&inner.ty) == "f64"
        {
            self.report(e.as_token.span,"as f32","unnecessary-precision",5,"Immediate f64 to f32 round trip. Check conversion and rounding semantics before eliminating the wider cast.");
        }
        visit::visit_expr_cast(self, e);
    }
    fn visit_expr_binary(&mut self, e: &syn::ExprBinary) {
        if matches!(
            e.op,
            syn::BinOp::Mul(_) | syn::BinOp::Div(_) | syn::BinOp::Rem(_)
        ) {
            self.target_math(e.op.span(), &e.left, Some(&e.right));
        }
        if let Some(l) = self.loops.last()
            && matches!(
                e.op,
                syn::BinOp::AddAssign(_) | syn::BinOp::Add(_) | syn::BinOp::Sub(_)
            )
            && let Expr::Binary(rhs) = &*e.right
            && matches!(rhs.op, syn::BinOp::Mul(_))
            && let (Expr::Index(a), Expr::Index(b)) = (&*rhs.left, &*rhs.right)
            && tokens(&a.index) == l.variable
            && tokens(&b.index) == l.variable
        {
            self.report(e.op.span(),"indexed multiply-add","simd-opportunity",5,"Unit-index multiply-add pattern. Check optimized machine code and compare chunked vectorization without changing deterministic rounding.");
        }
        visit::visit_expr_binary(self, e);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rules(body: &str) -> Vec<&'static str> {
        let source = format!("fn draw(){{{body}}}");
        inspect(
            "crates/render/src/example.rs",
            &syn::parse_file(&source).unwrap(),
        )
        .into_iter()
        .map(|f| f.rule)
        .collect()
    }
    #[test]
    fn flags_nested_bucket_growth_only() {
        let hits = |s| rules(s).contains(&"bucket-growth");
        assert!(hits(
            "for a in xs { for b in ys { grid.entry([a,b]).or_default().push(id); } }"
        ));
        assert!(!hits(
            "for a in xs { grid.entry(a).or_default().push(id); }"
        ));
        assert!(!hits("for a in xs { for b in ys { output.push((a,b)); } }"));
    }
    #[test]
    fn active_contact_rules() {
        for (rule, hit, control) in [
            (
                "contact-island-build",
                "self.islands(&manifolds,&joints);",
                "self.islands(&regions);",
            ),
            (
                "warm-map-rebuild",
                "self.contact_warm = rows.into_iter().collect();",
                "self.contact_warm = staged;",
            ),
            (
                "warm-point-lookup",
                "for p in points { self.contact_warm.get(&p.key); }",
                "self.contact_warm.get(&key);",
            ),
            (
                "contact-edge-sets",
                "touching_pairs(&self.contact_warm);",
                "touching_pairs(&debug_shapes);",
            ),
        ] {
            for (body, expected) in [(hit, true), (control, false)] {
                let source =
                    syn::parse_file(&format!("fn solve_contacts_step(){{{body}}}")).unwrap();
                assert_eq!(
                    inspect("solver.rs", &source).iter().any(|f| f.rule == rule),
                    expected,
                    "{rule}: {body}"
                );
            }
        }
    }
    #[test]
    fn dynamic_physics() {
        for (rule, hit, control) in [
            (
                "fixed-solver-passes",
                "for i in 0..velocity_iterations { self.solve_manifold(i); }",
                "for i in 0..iterations { if !self.solve_manifold(i) {break;} }",
            ),
            (
                "shape-projections",
                "for a in axes(x).chain(axes(y)) { project(x,a); }",
                "for a in axes(x).chain(axes(y)) { visit(a); }",
            ),
            (
                "owner-retain",
                "self.joints.retain(|_,d| !d.bodies.contains(id));",
                "self.joints.retain(|k,_| !removed.contains(k));",
            ),
            (
                "owner-filter",
                "self.colliders.iter().filter(|d| d.body == id);",
                "self.colliders.iter().filter(|d| d.enabled);",
            ),
            (
                "body-reconcile",
                "for id in topology.bodies.keys() { self.bodies.entry(id); }",
                "for id in changed { self.bodies.entry(id); }",
            ),
            (
                "uniform-gravity",
                "for b in bodies { config.gravity.scale(dt); }",
                "for b in bodies { config.gravity.scale(b.dt); }",
            ),
            (
                "contact-mass",
                "self.effective_mass(manifold.a, point);",
                "self.effective_mass(joint.a, point);",
            ),
        ] {
            for (code, expected) in [(hit, true), (control, false)] {
                let source = syn::parse_file(&format!("fn solve_contacts(){{{code}}}")).unwrap();
                assert_eq!(
                    inspect("solver.rs", &source).iter().any(|f| f.rule == rule),
                    expected,
                    "{rule}: {code}"
                );
            }
        }
    }
    #[test]
    fn physics_scaling() {
        let found = rules(
            "for (_, def) in &self.topology.colliders { if def.body != id { continue; } for tile in self.topology.colliders.values() { cast(tile); } }",
        );
        assert!(found.contains(&"collider-owner-scan"));
        assert!(found.contains(&"collider-rescan"));
        assert!(rules("let broad = BroadPhase::new();").contains(&"spatial-rebuild"));
        assert!(rules("let copy = self.bodies.clone();").contains(&"solver-state-copy"));
        let source =
            syn::parse_file("fn flight_window(){ let end = available.min(HORIZON); }").unwrap();
        assert!(
            inspect("solver.rs", &source)
                .iter()
                .any(|f| f.rule == "prediction-cap")
        );
        let control = rules(
            "for c in &self.colliders { for other in &self.colliders[c.body] {} for t in &other.colliders {} } let x = self.bodies[i].clone(); let broad = self.broad.query();",
        );
        for name in [
            "collider-rescan",
            "collider-owner-scan",
            "solver-state-copy",
            "spatial-rebuild",
            "prediction-cap",
        ] {
            assert!(!control.contains(&name), "{name}");
        }
    }
    #[test]
    fn selection_and_sort_callbacks() {
        assert!(
            rules("self.v.sort_unstable_by_key(|a| a.id); self.v.truncate(k);")
                .contains(&"sort-truncate")
        );
        assert!(rules("v.sort(); v.truncate(4);").contains(&"sort-truncate"));
        assert!(
            rules("v.sort_by_key(|a| ids.iter().position(|b| a == b));")
                .contains(&"comparison-work")
        );
        assert!(rules("v.sort_by(|a,b| a.to_lowercase().cmp(b));").contains(&"comparison-work"));
        for body in [
            "v.sort(); w.truncate(k);",
            "v.sort(); v.reverse(); v.truncate(k);",
            "v.sort_by_cached_key(|a| a.to_lowercase());",
            "v.sort_by_key(|a| a.x*a.y);",
            "get().sort(); get().truncate(2);",
        ] {
            let found = rules(body);
            assert!(
                !found.contains(&"sort-truncate") && !found.contains(&"comparison-work"),
                "{body}"
            );
        }
    }
    #[test]
    fn memory_and_storage() {
        for (body, rule) in [
            ("let _ = vec![0; count * count];", "quadratic-storage"),
            (
                "let _ = Vec::with_capacity(n.saturating_mul(n));",
                "quadratic-storage",
            ),
            ("let _ = vec![vec![0; w]; h];", "row-allocations"),
            ("let mut a = [0u32; 4096];", "large-local"),
            ("let _ = std::fs::read(path);", "whole-file"),
            (
                "let _ = include_bytes!(\"big.bin\").to_vec();",
                "embedded-copy",
            ),
            (
                "for x in xs { v.reserve_exact(1); v.push(x); }",
                "exact-growth",
            ),
            (
                "items.iter().for_each(|_| v.shrink_to_fit());",
                "shrink-loop",
            ),
            ("for i in ids { rows.rotate_left(1); }", "rotate-loop"),
            (
                "for i in ids { let _ = map.values().nth(i); }",
                "indexed-scan",
            ),
        ] {
            assert!(rules(body).contains(&rule), "{rule}: {body}");
        }
    }

    #[test]
    fn cold_trim_and_embed_boundary() {
        let file = format!("perf-embed-{}.bin", std::process::id());
        let path = std::path::Path::new("target").join(&file);
        std::fs::create_dir_all("target").unwrap();
        let src =
            format!(r#"fn load() {{ v.shrink_to_fit(); let bytes = include_bytes!("{file}"); }}"#);
        let ast = syn::parse_file(&src).unwrap();
        for n in [65535, 65536] {
            std::fs::write(&path, vec![0; n]).unwrap();
            let rules: Vec<_> = inspect("target/input.rs", &ast)
                .iter()
                .map(|r| r.rule)
                .collect();
            assert_eq!(rules.contains(&"large-embed"), n == 65536);
            assert!(!rules.contains(&"shrink-loop"));
        }
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn memory_controls() {
        let got = rules(
            r#"
            let _ = vec![0; width * height];
            let _ = vec![Vec::new(); count];
            let _ = [0u8; 2048];
            let _ = image.read(buf);
            let _ = include_bytes!("icon.bin");
            for i in ids { hash.rotate_left(1); values[i].rotate_right(7); v.reserve(1); let x = v.iter().nth(i); }
        "#,
        );
        for r in [
            "quadratic-storage",
            "row-allocations",
            "large-local",
            "whole-file",
            "embedded-copy",
            "exact-growth",
            "shrink-loop",
            "indexed-scan",
            "rotate-loop",
        ] {
            assert!(!got.contains(&r), "{r}");
        }
    }
    #[test]
    fn culling_order() {
        assert_eq!(
            rules(
                "for inst in items{ let Some(p)=self.ensure_posed(inst) else{continue;}; let show=sight.shows(p.bounds); }"
            ),
            ["late-culling"]
        );
        assert!(
            rules("for inst in items{if sight.shows(inst){self.ensure_posed(inst);}}").is_empty()
        );
        assert!(rules("for inst in items{ self.ensure_posed(inst); } for inst in items {sight.shows(inst);}").is_empty());
    }
    #[test]
    fn full_mesh_draws() {
        assert_eq!(
            rules(
                "for mesh in meshes { pass.set_pipeline(pipe); pass.draw_indexed(0..mesh.index_count,0,0..1);}"
            ),
            ["batch-break", "missing-lod"]
        );
        assert!(rules("for mesh in meshes { let part=mesh.pick_lod(); pass.draw_indexed(0..part.index_count,0,0..1);}").is_empty());
        assert!(rules("for mesh in meshes {pass.set_bind_group(g); pass.draw_indexed(0..mesh.index_count,0,0..count);}").is_empty());
    }
    #[test]
    fn pose_costs() {
        assert_eq!(
            rules(
                "for part in m.submeshes.iter(){s.skin_matrices(rig);list.alloc_skin_pose(&bones);}"
            ),
            ["redundant-skinning", "duplicate-palette"]
        );
        assert_eq!(
            rules("for c in cameras { self.evaluate_pose(); }"),
            ["multipass-duplication"]
        );
        assert_eq!(
            rules("bones.iter().map(|b|pose.world_trs(b));"),
            ["hierarchy-rewalk"]
        );
        assert_eq!(
            rules("s.skin_matrices(rig); s.skin_matrices(rig);"),
            ["redundant-skinning"]
        );
        assert!(
            rules(
                "for part in parts {if cache.get(part).is_none() {list.alloc_skin_pose(&bones);}}"
            )
            .is_empty()
        );
    }
    #[test]
    fn gpu_transfers() {
        assert_eq!(
            rules("slice.map_async(mode,cb); device.poll(Wait);"),
            ["gpu-roundtrip"]
        );
        assert!(rules("slice.map_async(mode,cb);device.poll(Poll);").is_empty());
        assert_eq!(
            rules("queue.write_buffer(&b,0,cast_slice(&vertices));"),
            ["oversized-upload", "missing-dirty-check"]
        );
        assert_eq!(
            rules("if mesh.dirty {queue.write_buffer(&b,0,cast_slice(&vertices));}"),
            ["oversized-upload"]
        );
        assert!(rules("queue.write_buffer(&b,0,cast_slice(&vertices[..n]));").is_empty());
    }
    #[test]
    fn scratch_and_reuse() {
        assert_eq!(
            rules(
                "self.mesh_cache.clear();let a=[0;512]; for v in verts {let q=a.clone(); cam.inverse(); v.inverse();}"
            ),
            ["cache-thrashing", "large-value-copy", "invariant-work"]
        );
        assert_eq!(
            rules("xs.iter().collect::<Vec<_>>().len();"),
            ["temporary-collection"]
        );
        assert_eq!(
            rules("for i in input.to_vec() {}"),
            ["temporary-collection"]
        );
        assert!(rules("let a=[0;4]; for v in verts {let q=a.clone();v.inverse();}").is_empty());
    }
    #[test]
    fn arithmetic_patterns() {
        assert_eq!(
            rules(
                "for i in 0..n { let p=vertices[indices[i]]; let y=x as f64 as f32; sum+=a[i]*b[i];}"
            ),
            ["data-locality", "unnecessary-precision", "simd-opportunity"]
        );
        assert!(
            rules("for i in 0..n { let p=vertices[i]; let y=x as f64; sum+=a[i]*b[j];}").is_empty()
        );
    }
    #[test]
    fn parallel_patterns() {
        assert_eq!(
            rules(
                "items.par_iter().for_each(|i| {inner.par_iter();counts[i].fetch_add(1,Relaxed);});"
            ),
            ["parallel-overhead", "false-sharing"]
        );
        assert!(
            rules("items.iter().for_each(|i| {inner.par_iter();counts[i].fetch_add(1,Relaxed);});")
                .is_empty()
        );
    }
}
