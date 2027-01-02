//! Syntax leads for constrained builds. These checks cannot infer lowered types.
use super::*;

fn stack_bytes(ty: &syn::Type) -> Option<usize> {
    match ty {
        syn::Type::Array(a) => int(&a.len)?.checked_mul(stack_bytes(&a.elem)?),
        syn::Type::Path(p) => Some(match p.path.get_ident()?.to_string().as_str() {
            "u8" | "i8" | "bool" => 1,
            "u16" | "i16" => 2,
            "u32" | "i32" | "f32" => 4,
            "u64" | "i64" | "f64" => 8,
            "u128" | "i128" => 16,
            _ => return None,
        }),
        _ => None,
    }
}

impl Engine<'_> {
    fn small_target(&self) -> bool {
        [
            "/handheld/",
            "/render_mono/",
            "/dropline/",
            "/fixed/",
            "/web/",
            "/android_native/",
            "/ios_native/",
        ]
        .iter()
        .any(|s| self.path.contains(s))
    }
    fn web_target(&self) -> bool {
        self.path.contains("/web/") || self.path.contains("wasm")
    }
    fn frame_target(&self) -> bool {
        self.small_target()
            && (self.hot
                || !self.loops.is_empty()
                || has(
                    &self.function,
                    &["paint", "span", "run", "hud", "words", "card"],
                ))
    }
    pub(super) fn target_function(&mut self, sig: &syn::Signature, b: &syn::Block) {
        if self.path.ends_with("/session.rs") && has(&self.function, &["step", "tick"]) {
            let code = tokens(b);
            if code.contains(". ctx (")
                && code.contains(". last =")
                && code.contains(". into_parts (")
                && !code.contains(". reuse_events (")
            {
                self.report(sig.ident.span(),"tick output","event-buffer-reset",9,
                    "A fresh context replaces the previous tick's event list. Profile recurring sounds or inputs. Recycle small buffers only when no recorded history owns them.");
            }
        }
        if sig.generics.type_params().next().is_some()
            && b.brace_token
                .span
                .close()
                .end()
                .line
                .saturating_sub(b.brace_token.span.open().start().line)
                >= 60
        {
            self.report(sig.ident.span(),"generic body","mono-size",5,
                "A long generic routine may be emitted for many types. Inspect linked symbols per target and extract a non-generic core where code is duplicated.");
        }
    }
    pub(super) fn target_local(&mut self, l: &syn::Local) {
        let declared = if let syn::Pat::Type(t) = &l.pat {
            stack_bytes(&t.ty)
        } else {
            None
        };
        if let Some(n) = declared.or_else(|| literal_bytes(&l.init.as_ref()?.expr))
            && n >= 2048
        {
            self.report(l.span(),&format!("{n} bytes"),"stack-array",8,
                "Large local array. Check stack high water on device, especially nested calls and interrupts. Consider reusable caller storage.");
        }
    }
    pub(super) fn target_math(&mut self, span: Span, expr: &Expr, other: Option<&Expr>) {
        if !self.frame_target() {
            return;
        }
        let a = tokens(expr);
        let b = other.map(tokens).unwrap_or_default();
        let uses = |k: &[&str]| has(&a, k) || has(&b, k);
        if uses(&["i64", "u64", "i128", "u128"])
            || ["i64", "u64", "i128", "u128"]
                .iter()
                .any(|t| a.ends_with(t) || b.ends_with(t))
        {
            self.report(span,"wide arithmetic","wide-math",9,
                "Wide arithmetic in constrained code can lower to software helpers. Prove bounds, retain signed rounding and keep a checked fallback before narrowing.");
        }
        if uses(&["f64", "f32"])
            || ["f32", "f64"]
                .iter()
                .any(|t| a.ends_with(t) || b.ends_with(t))
        {
            self.report(span,"float conversion","frame-float",6,
                "Check floating point work in a constrained loop. Hoist conversions or constants only after checking precision and deterministic output.");
        }
    }
    pub(super) fn target_alloc(&mut self, span: Span, name: &str) {
        if self.frame_target() {
            self.report(span,name,"frame-heap",8,
                "Potential frame allocation. Verify allocator counts and reuse capacity or borrowed data. Check retained bytes after a large frame.");
        }
    }
    fn boundary(&mut self, span: Span, name: &str) {
        self.report(span,name,"js-boundary",8,
            "A per-frame host call or copy may cross the Wasm boundary. Measure transitions and batch payloads without retaining detached views.");
    }
    pub(super) fn target_call(&mut self, p: &syn::Path, seg: &syn::PathSegment, arity: usize) {
        let name = seg.ident.to_string();
        if name == "memory_grow" {
            self.growth(seg.ident.span());
        }
        if matches!(name.as_str(), "with_capacity" | "new" | "from")
            && p.segments.iter().rev().nth(1).is_some_and(|s| {
                matches!(s.ident.to_string().as_str(), "Box" | "Rc" | "Arc")
                    || (name != "new" && (s.ident == "Vec" || s.ident == "String"))
            })
        {
            self.target_alloc(seg.ident.span(), &name);
        }
        if (self.hot || !self.loops.is_empty())
            && p.segments.iter().any(|s| {
                matches!(
                    s.ident.to_string().as_str(),
                    "js_sys" | "web_sys" | "JsValue" | "Reflect" | "Uint8Array"
                )
            })
        {
            self.boundary(seg.ident.span(), &name);
        }
        if seg.ident == "inside"
            && arity == 3
            && self.path.contains("/render_mono/")
            && !self.loops.is_empty()
        {
            self.report(seg.ident.span(),"inside","span-edge-mask",9,
                "Only edge words need clipping. Profile a bulk interior write for opaque spans while preserving row padding, patterns and blend modes.");
        }
    }
    fn growth(&mut self, span: Span) {
        self.report(span,"grow","wasm-growth",9,
            "Wasm linear memory growth can stall frames and invalidate JS views. Measure page growth and reserve bounded scratch before play.");
    }
    pub(super) fn target_method(&mut self, e: &syn::ExprMethodCall, name: &str, rx: &str) {
        if self.small_target() && matches!(name,"line"|"polyline"|"stroke") &&
            e.args.iter().any(|arg| matches!(arg,Expr::Macro(m) if m.mac.path.is_ident("vec"))
                || matches!(arg,Expr::MethodCall(m) if m.method=="collect" || m.method=="to_vec")){
            self.report(e.method.span(),name,"stroke-buffer",9,
                "A stroke receives a newly owned vertex array. Pass an iterator and reuse bounded ring and point buffers. Exercise lines leaving and returning to the view.");
        }
        if self.path.ends_with("/draw.rs")
            && self.function == "clear"
            && name == "clear"
            && rx == "scratch . lines"
        {
            self.report(e.method.span(),name,"discarded-strokes",7,
                "Dropping spare stroke buffers on every clear can allocate again when the camera reverses. Measure alternating visibility and cap retained capacity.");
        }

        if matches!(
            name,
            "div_euclid" | "rem_euclid" | "wrapping_mul" | "saturating_mul"
        ) {
            self.target_math(e.method.span(), &e.receiver, e.args.first());
        }
        if matches!(
            name,
            "to_vec" | "to_string" | "into_boxed_slice" | "collect"
        ) {
            self.target_alloc(e.method.span(), name);
        }
        if !self.web_target() {
            return;
        }
        if name == "grow" && has(rx, &["memory", "wasm"]) {
            self.growth(e.method.span());
        }
        if (self.hot || !self.loops.is_empty())
            && matches!(
                name,
                "call0"
                    | "call1"
                    | "call2"
                    | "call3"
                    | "apply"
                    | "set_index"
                    | "get_index"
                    | "post_message"
                    | "copy_from"
                    | "copy_to"
                    | "put_image_data"
                    | "get_image_data"
                    | "get_bounding_client_rect"
            )
        {
            self.boundary(e.method.span(), name);
        }
    }
}

#[test]
fn constrained_checks() {
    for (rule, hit, control) in [
        ("wide-math", "let a=(x as i64)/n;", "let a=x/n;"),
        ("frame-float", "let a=(x as f64)*n;", "let a=x*n;"),
        ("stack-array", "let x:[u32;512]=f();", "let x=[0u8;256];"),
        (
            "frame-heap",
            "let x=format!(\"{}\",n);",
            "let x=Vec::new();",
        ),
        ("js-boundary", "callback.call1(a,b);", "update(a,b);"),
        ("wasm-growth", "memory.grow(2);", "plant.grow(2);"),
        (
            "span-edge-mask",
            "for x in words {inside(x,a,b);}",
            "inside(x,a,b);",
        ),
    ] {
        for (src, expected) in [(hit, true), (control, false)] {
            let file = syn::parse_file(&format!("fn draw(){{{src}}}")).unwrap();
            assert_eq!(
                inspect("crates/render_mono/src/wasm.rs", &file)
                    .iter()
                    .any(|f| f.rule == rule),
                expected,
                "{rule} {src}"
            );
        }
    }
    let body = "draw();\n".repeat(65);
    for ty in ["<T>", ""] {
        let file = syn::parse_file(&format!("fn run{ty}(){{{body}}}")).unwrap();
        assert_eq!(
            inspect("test.rs", &file)
                .iter()
                .any(|f| f.rule == "mono-size"),
            !ty.is_empty()
        );
    }
}

#[test]
fn allocation_patterns() {
    for (file, rule, hit, control) in [
        (
            "session.rs",
            "event-buffer-reset",
            "let c=self.ctx(t);self.last=c.into_parts();",
            "let c=self.ctx(t);c.reuse_events(&mut self.last);self.last=c.into_parts();",
        ),
        (
            "draw.rs",
            "discarded-strokes",
            "scratch.lines.clear();",
            "current.lines.clear();",
        ),
        (
            "look.rs",
            "stroke-buffer",
            "pen.line(vec![a,b],2);",
            "pen.line([a,b],2);",
        ),
        (
            "look.rs",
            "stroke-buffer",
            "pen.line(w.map(f).collect(),2);",
            "pen.line(w.map(f),2);",
        ),
    ] {
        for (body, expected) in [(hit, true), (control, false)] {
            let name = if file == "session.rs" {
                "step_with"
            } else {
                "clear"
            };
            let source = syn::parse_file(&format!("fn {name}(){{{body}}}")).unwrap();
            assert_eq!(
                inspect(&format!("crates/dropline/src/{file}"), &source)
                    .iter()
                    .any(|f| f.rule == rule),
                expected,
                "{body}"
            );
        }
    }
}

#[test]
fn keep_diagnostic_and_test_leads_below_gameplay() {
    let file = syn::parse_file(
        r#"
        fn draw() { let label=format!("{}",x); device.log(&format!("{}",x)); }
        #[test] fn draw_check() { let label=format!("{}",x); }
    "#,
    )
    .unwrap();
    let scores: Vec<_> = inspect("crates/handheld/src/sample.rs", &file)
        .into_iter()
        .filter(|f| f.rule == "frame-heap")
        .map(|f| f.score)
        .collect();
    assert_eq!(scores.len(), 3);
    assert!(scores[0] > scores[1] && scores[0] > scores[2]);
}
