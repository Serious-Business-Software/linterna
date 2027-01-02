//! High-cost combinations. These heuristics inspect syntax, not runtime paths.
//! "Before" means source order in a loop, not dominance. Matching expressions
//! can refer to mutated data. Cache, LOD and dirty checks in helpers are invisible.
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

impl<'a> Visit<'a> for Engine<'_> {
    fn visit_item_fn(&mut self, f: &syn::ItemFn) {
        self.body(&f.sig, &f.block);
    }
    fn visit_impl_item_fn(&mut self, f: &syn::ImplItemFn) {
        self.body(&f.sig, &f.block);
    }
    fn visit_trait_item_fn(&mut self, f: &syn::TraitItemFn) {
        if let Some(b) = &f.default {
            self.body(&f.sig, b);
        }
    }
    fn visit_local(&mut self, l: &syn::Local) {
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
        self.visit_expr(&e.expr);
        if collection(&e.expr) {
            self.report(e.expr.span(),"for","temporary-collection",6,"An eager collection is consumed directly by a loop. Check borrowing requirements and iterate the source when possible.");
        }
        self.repeat(e.for_token.span, tokens(&e.expr), tokens(&e.pat), |s| {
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
    fn visit_expr_method_call(&mut self, e: &syn::ExprMethodCall) {
        self.visit_expr(&e.receiver);
        let name = e.method.to_string();
        let rx = tokens(&e.receiver);
        if matches!(
            name.as_str(),
            "iter" | "iter_mut" | "into_iter" | "len" | "is_empty" | "first" | "last" | "contains"
        ) && collection(&e.receiver)
        {
            self.report(e.method.span(),&name,"temporary-collection",6,"Collection feeds one immediate consumer. Check streaming the source or using a direct iterator reduction.");
        }
        self.operation(&e.method, &rx, &e.args);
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
    }
    fn visit_expr_call(&mut self, e: &syn::ExprCall) {
        if let Expr::Path(p) = &*e.func
            && let Some(seg) = p.path.segments.last()
        {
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
