//! Conformance test 11 of the render contract: the engine's rules refuse bindings, entry points, reserved names and
//! a missing or mistyped required function, and cap a file at 64 KiB, before naga parses anything.

use game::render::ShaderKind;
use render::shader::{MAX_SOURCE_BYTES, ShaderError, ShaderErrorKind, check};

const MATERIAL: &str = "fn material(i: LnMaterialIn) -> vec4<f32> {\n    return ln_sprite(i);\n}\n";
const POST: &str = "fn post(i: LnPostIn) -> vec4<f32> {\n    return ln_source(i.uv);\n}\n";

fn refused(kind: ShaderKind, src: &str) -> ShaderError {
    let err = check(kind, "t", src).expect_err(src);
    assert_eq!(err.kind, ShaderErrorKind::Rules, "{src}: {err}");
    assert_eq!(err.shader, "t");
    err
}

fn at(err: &ShaderError) -> (Option<u32>, Option<u32>) {
    (err.line, err.column)
}

#[test]
fn plain_shaders_of_each_kind_pass_the_rules() {
    check(ShaderKind::Material, "flash", MATERIAL).unwrap();
    check(ShaderKind::Post, "crt", POST).unwrap();
    let spelled = "fn material(input: LnMaterialIn,) -> vec4f { return ln_sprite(input); }";
    check(ShaderKind::Material, "flash", spelled).unwrap();
    // Forbidden words inside comments are not code.
    let commented =
        format!("// @group(0) @binding(1)\n/* outer /* @vertex */ override */\n{MATERIAL}");
    check(ShaderKind::Material, "flash", &commented).unwrap();
}

#[test]
fn bindings_and_entry_points_are_refused_where_they_are_written() {
    let cases = [
        "@group(0) var<uniform> u: vec4<f32>;",
        "@binding(3) var<uniform> u: vec4<f32>;",
        "@vertex fn v() -> @builtin(position) vec4<f32> { return vec4<f32>(); }",
        "@fragment fn f() -> @location(0) vec4<f32> { return vec4<f32>(); }",
        "@compute fn c() {}",
        "@ workgroup_size(1) fn c() {}",
    ];
    for case in cases {
        let err = refused(ShaderKind::Material, &format!("{MATERIAL}\n  {case}\n"));
        assert_eq!(at(&err), (Some(5), Some(3)), "{case}: {err}");
        assert!(err.message.contains('@'), "{err}");
    }
    // A blank space that only naga's lexer knows about still separates the attribute.
    let hidden = format!("{MATERIAL}@\u{200e}group(0) var<uniform> u: f32;\n");
    assert_eq!(
        at(&refused(ShaderKind::Material, &hidden)),
        (Some(4), Some(1))
    );
    // A line comment ends at a carriage return too, so code after one is checked.
    let after_cr = format!("{MATERIAL}// note\r@binding(0) var<uniform> u: f32;\n");
    refused(ShaderKind::Material, &after_cr);
}

#[test]
fn overrides_workgroup_memory_and_enable_directives_are_refused() {
    let enable = refused(ShaderKind::Material, &format!("enable f16;\n{MATERIAL}"));
    assert_eq!(at(&enable), (Some(1), Some(1)));
    let over = refused(ShaderKind::Post, &format!("{POST}override k: f32 = 1.0;\n"));
    assert_eq!(at(&over), (Some(4), Some(1)));
    let shared = refused(
        ShaderKind::Post,
        &format!("{POST}var<workgroup> w: array<f32, 4>;\n"),
    );
    assert_eq!(at(&shared), (Some(4), Some(1)));
    // naga reserves the word everywhere, so the rule refuses it anywhere, at its position.
    let later = refused(ShaderKind::Post, &format!("// note\n{POST}enable f16;\n"));
    assert_eq!(at(&later), (Some(5), Some(1)));
}

#[test]
fn reserved_names_cannot_be_declared() {
    let cases = [
        ("fn ln_helper() -> f32 { return 1.0; }", 8),
        ("struct LnThing { a: f32 }", 12),
        ("const ln_k = 1.0;", 11),
        ("alias LnV = vec4<f32>;", 11),
        ("var<private> ln_p: f32;", 18),
        ("fn helper(ln_x: f32) -> f32 { return ln_x; }", 15),
        ("struct S { ln_m: f32 }", 16),
    ];
    for (case, column) in cases {
        let err = refused(ShaderKind::Material, &format!("{MATERIAL}    {case}\n"));
        assert_eq!(at(&err), (Some(4), Some(column)), "{case}: {err}");
        assert!(err.message.contains("reserved"), "{err}");
    }
    // Declaring a public name is refused too.
    let frame = refused(
        ShaderKind::Material,
        &format!("{MATERIAL}var<private> ln_frame: f32;\n"),
    );
    assert!(frame.message.contains("reserved"), "{frame}");
}

#[test]
fn private_prelude_items_and_the_other_kinds_helpers_are_refused() {
    let private = "fn material(i: LnMaterialIn) -> vec4<f32> {\n    return ln_params[0];\n}\n";
    let err = refused(ShaderKind::Material, private);
    assert_eq!(at(&err), (Some(2), Some(12)));
    assert!(err.message.contains("ln_params"), "{err}");
    let source_in_material =
        "fn material(i: LnMaterialIn) -> vec4<f32> { return ln_source(i.uv); }";
    assert_eq!(
        at(&refused(ShaderKind::Material, source_in_material)),
        (Some(1), Some(52))
    );
    let sprite_in_post = "fn post(i: LnPostIn) -> vec4<f32> { return ln_sprite_at(i, i.uv); }";
    refused(ShaderKind::Post, sprite_in_post);
    let material_input_in_post =
        "fn post(i: LnPostIn) -> vec4<f32> { var m: LnMaterialIn; return m.tint; }";
    refused(ShaderKind::Post, material_input_in_post);
    // Every public helper of each kind passes the rules.
    let all = "fn material(i: LnMaterialIn) -> vec4<f32> {\n    let f: LnFrame = ln_frame;\n    \
               return ln_sprite(i) + ln_sprite_at(i, i.uv) + ln_param(0u) + ln_extra0(i.uv) + ln_extra1(i.uv) * f.time;\n}\n";
    check(ShaderKind::Material, "t", all).unwrap();
    let all = "fn post(i: LnPostIn) -> vec4<f32> {\n    let f: LnFrame = ln_frame;\n    \
               return ln_source(i.uv) + ln_source_px(vec2<i32>(i.px)) + ln_param(1u) + ln_extra0(i.uv) + ln_extra1(i.uv) * f.time;\n}\n";
    check(ShaderKind::Post, "t", all).unwrap();
}

#[test]
fn the_required_function_must_exist_with_the_exact_signature() {
    let missing = refused(ShaderKind::Material, "fn helper() -> f32 { return 1.0; }");
    assert_eq!(at(&missing), (None, None));
    assert!(
        missing
            .message
            .contains("fn material(i: LnMaterialIn) -> vec4<f32>"),
        "{missing}"
    );
    // A post shader must provide `post`, not `material`.
    let wrong_kind = refused(
        ShaderKind::Post,
        "fn material(i: LnPostIn) -> vec4<f32> { return ln_source(i.uv); }",
    );
    assert!(
        wrong_kind
            .message
            .contains("fn post(i: LnPostIn) -> vec4<f32>"),
        "{wrong_kind}"
    );
    let mistyped = [
        "fn material(i: LnMaterialIn) -> vec3<f32> { return vec3<f32>(); }",
        "fn material(i: LnPostIn) -> vec4<f32> { return vec4<f32>(); }",
        "fn material(i: LnMaterialIn, j: f32) -> vec4<f32> { return vec4<f32>(); }",
        "fn material() -> vec4<f32> { return vec4<f32>(); }",
        "fn material(i: LnMaterialIn) { }",
        "fn material(i: LnMaterialIn) -> @location(0) vec4<f32> { return vec4<f32>(); }",
    ];
    for case in mistyped {
        let err = refused(ShaderKind::Material, &format!("\n\n {case}"));
        assert_eq!(at(&err), (Some(3), Some(2)), "{case}: {err}");
    }
}

#[test]
fn files_over_64_kib_are_refused() {
    assert_eq!(MAX_SOURCE_BYTES, 65536);
    let pad = |n: usize| format!("{MATERIAL}//{}", "x".repeat(n - MATERIAL.len() - 2));
    check(ShaderKind::Material, "t", &pad(65536)).unwrap();
    let err = refused(ShaderKind::Material, &pad(65537));
    assert_eq!(at(&err), (None, None));
    assert!(err.message.contains("65537"), "{err}");
}
