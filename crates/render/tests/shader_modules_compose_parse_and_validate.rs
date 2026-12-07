//! A game shader is composed as its own source, then the prelude, then the entry points (render contract, WGSL ABI),
//! parsed and validated by naga, and every parse or validation error points into the game's own file.

use game::render::ShaderKind;
use render::shader::{ShaderError, ShaderErrorKind, check, compose};

const MATERIAL: &str = "fn material(i: LnMaterialIn) -> vec4<f32> {\n    return ln_sprite(i);\n}\n";
const POST: &str = "fn post(i: LnPostIn) -> vec4<f32> {\n    return ln_source(i.uv);\n}\n";

fn refused(kind: ShaderKind, src: &str, expected: ShaderErrorKind) -> ShaderError {
    let err = check(kind, "glow", src).expect_err(src);
    assert_eq!(err.kind, expected, "{src}: {err}");
    assert_eq!(err.shader, "glow");
    err
}

fn at(err: &ShaderError) -> (Option<u32>, Option<u32>) {
    (err.line, err.column)
}

#[test]
fn the_game_source_comes_first_then_the_prelude_and_entry_points() {
    let material = check(ShaderKind::Material, "flash", MATERIAL).unwrap();
    assert_eq!(material.name, "flash");
    assert_eq!(material.kind, ShaderKind::Material);
    assert_eq!(material.composed, compose(ShaderKind::Material, MATERIAL));
    let rest = material.composed.strip_prefix(MATERIAL).unwrap();
    assert!(rest.starts_with('\n'));
    let order = [
        "struct LnFrame",
        "struct LnMaterialIn",
        "@vertex",
        "@fragment",
    ];
    let places: Vec<usize> = order.iter().map(|w| rest.find(w).unwrap()).collect();
    assert!(places.windows(2).all(|p| p[0] < p[1]), "{places:?}");
    assert!(!rest.contains("LnPostIn"));
    let post = check(ShaderKind::Post, "crt", POST).unwrap();
    let rest = post.composed.strip_prefix(POST).unwrap();
    assert!(rest.contains("struct LnPostIn") && !rest.contains("LnMaterialIn"));
    // A file without a final newline still keeps its last line to itself.
    let bare = MATERIAL.trim_end();
    assert!(compose(ShaderKind::Material, bare).starts_with(&format!("{bare}\n")));
}

#[test]
fn every_public_helper_parses_and_validates() {
    let material = "fn material(i: LnMaterialIn) -> vec4<f32> {\n    let f: LnFrame = ln_frame;\n    \
                    let c = ln_sprite(i) + ln_sprite_at(i, i.uv) + ln_param(0u) + ln_extra0(i.uv);\n    \
                    return c + ln_extra1(i.frag_px * f.texel) * (f.time + f.alpha + f32(f.tick + f.tick_rate) + f.virtual_px) * i.custom * i.tint;\n}\n";
    check(ShaderKind::Material, "all", material).unwrap();
    let post = "fn post(i: LnPostIn) -> vec4<f32> {\n    let f: LnFrame = ln_frame;\n    \
                let c = ln_source(i.uv) + ln_source_px(vec2<i32>(i.px)) + ln_param(7u) + ln_extra0(i.uv);\n    \
                return c + ln_extra1(i.uv) * f.resolution.x;\n}\n";
    check(ShaderKind::Post, "all", post).unwrap();
}

#[test]
fn loops_constants_structs_derivatives_and_discard_are_accepted() {
    let blur = "const W = array<f32, 3>(0.25, 0.5, 0.25);\nstruct Tap { weight: f32 }\n\
                fn post(i: LnPostIn) -> vec4<f32> {\n    var c = vec4<f32>(0.0);\n    \
                for (var k = 0; k < 3; k++) {\n        let t = Tap(W[k]);\n        \
                c += t.weight * ln_source(i.uv + vec2<f32>(f32(k - 1), 0.0) * ln_frame.texel);\n    }\n    \
                return c * smoothstep(0.0, 1.0, fwidth(i.uv.x) + dpdx(i.uv.y) + dpdy(i.uv.x));\n}\n";
    check(ShaderKind::Post, "blur", blur).unwrap();
    let cut = "fn material(i: LnMaterialIn) -> vec4<f32> {\n    if i.tint.a < 0.5 {\n        discard;\n    }\n    \
               return ln_sprite(i);\n}\n";
    check(ShaderKind::Material, "cut", cut).unwrap();
}

#[test]
fn parse_and_type_errors_point_into_the_game_file() {
    let syntax = "fn material(i: LnMaterialIn) -> vec4<f32> {\n    let a = 1.0\n    return ln_sprite(i) * a;\n}\n";
    let err = refused(ShaderKind::Material, syntax, ShaderErrorKind::Parse);
    assert_eq!(at(&err), (Some(3), Some(5)));
    assert!(err.message.contains("expected `;`"), "{err}");
    let typed = "fn material(i: LnMaterialIn) -> vec4<f32> {\n    let a: f32 = 1u;\n    return ln_sprite(i) * a;\n}\n";
    let err = refused(ShaderKind::Material, typed, ShaderErrorKind::Parse);
    assert_eq!(at(&err), (Some(2), Some(9)));
    assert!(
        err.message.contains("`f32`") && err.message.contains("`u32`"),
        "{err}"
    );
    let unknown =
        "fn material(i: LnMaterialIn) -> vec4<f32> {\n    return ln_sprite(i) * glow;\n}\n";
    let err = refused(ShaderKind::Material, unknown, ShaderErrorKind::Parse);
    assert_eq!(at(&err), (Some(2), Some(27)));
    assert!(err.message.contains("glow"), "{err}");
    let recursive = "fn f(x: f32) -> f32 {\n    return f(x);\n}\n\
                     fn post(i: LnPostIn) -> vec4<f32> {\n    return vec4<f32>(f(1.0));\n}\n";
    let err = refused(ShaderKind::Post, recursive, ShaderErrorKind::Parse);
    assert_eq!(at(&err), (Some(1), Some(4)));
    // An unterminated comment swallows the prelude; it is still a parse error and never a panic.
    let open = format!("{MATERIAL}/* never closed\n");
    refused(ShaderKind::Material, &open, ShaderErrorKind::Parse);
}

#[test]
fn validation_errors_point_into_the_game_file() {
    let bounds = "fn material(i: LnMaterialIn) -> vec4<f32> {\n    let a = array<f32, 4>(1.0, 2.0, 3.0, 4.0);\n    \
                  return vec4<f32>(a[5]);\n}\n";
    let err = refused(ShaderKind::Material, bounds, ShaderErrorKind::Validate);
    assert_eq!(at(&err), (Some(3), Some(22)));
    assert!(err.message.contains("'material' is invalid"), "{err}");
    assert!(err.message.contains("out of"), "{err}");
    assert_eq!(
        err.to_string(),
        format!("shaders/glow.wgsl:3:22: validate: {}", err.message)
    );
}
