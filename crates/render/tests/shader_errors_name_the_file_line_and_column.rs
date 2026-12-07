//! Conformance test 10 of the render contract: rules, parse, type, validation and portability errors name the game's
//! own file, line and column, and print as `shaders/<shader>.wgsl:<line>:<column>: <kind>: <message>`.

use game::render::ShaderKind;
use render::shader::{ShaderError, ShaderErrorKind, check};

fn error(kind: ShaderErrorKind, line: Option<u32>, column: Option<u32>) -> ShaderError {
    ShaderError {
        shader: "flash".to_string(),
        kind,
        line,
        column,
        message: "it broke".to_string(),
    }
}

/// The error for `src`, checked as a material named `glow`, with its kind, line and column.
fn located(src: &str) -> (ShaderErrorKind, Option<u32>, Option<u32>, String) {
    let err = check(ShaderKind::Material, "glow", src).expect_err(src);
    assert_eq!(err.shader, "glow");
    let at = match (err.line, err.column) {
        (Some(l), Some(c)) => format!(":{l}:{c}"),
        _ => String::new(),
    };
    let word = format!("{:?}", err.kind).to_lowercase();
    assert_eq!(
        err.to_string(),
        format!("shaders/glow.wgsl{at}: {word}: {}", err.message)
    );
    (err.kind, err.line, err.column, err.message)
}

#[test]
fn errors_print_the_file_line_column_kind_and_message() {
    let cases = [
        (ShaderErrorKind::Rules, "rules"),
        (ShaderErrorKind::Parse, "parse"),
        (ShaderErrorKind::Validate, "validate"),
        (ShaderErrorKind::Portability, "portability"),
        (ShaderErrorKind::Pipeline, "pipeline"),
        (ShaderErrorKind::Unknown, "unknown"),
    ];
    for (kind, word) in cases {
        let full = error(kind, Some(12), Some(7)).to_string();
        assert_eq!(full, format!("shaders/flash.wgsl:12:7: {word}: it broke"));
    }
    assert_eq!(
        error(ShaderErrorKind::Parse, Some(3), None).to_string(),
        "shaders/flash.wgsl:3: parse: it broke"
    );
    assert_eq!(
        error(ShaderErrorKind::Unknown, None, None).to_string(),
        "shaders/flash.wgsl: unknown: it broke"
    );
}

#[test]
fn each_kind_of_error_points_at_the_game_file() {
    let rules = "fn material(i: LnMaterialIn) -> vec4<f32> {\n    return ln_sprite(i);\n}\n  @group(0) var<uniform> u: f32;\n";
    let (kind, line, column, _) = located(rules);
    assert_eq!(
        (kind, line, column),
        (ShaderErrorKind::Rules, Some(4), Some(3))
    );

    let syntax = "fn material(i: LnMaterialIn) -> vec4<f32> {\n    let a = 1.0\n    return ln_sprite(i) * a;\n}\n";
    let (kind, line, column, message) = located(syntax);
    assert_eq!(
        (kind, line, column),
        (ShaderErrorKind::Parse, Some(3), Some(5))
    );
    assert!(message.contains("expected `;`"), "{message}");

    let typed = "fn material(i: LnMaterialIn) -> vec4<f32> {\n    let a: f32 = 1u;\n    return ln_sprite(i) * a;\n}\n";
    let (kind, line, column, message) = located(typed);
    assert_eq!(
        (kind, line, column),
        (ShaderErrorKind::Parse, Some(2), Some(9))
    );
    assert!(message.contains("`u32`"), "{message}");

    let invalid = "fn material(i: LnMaterialIn) -> vec4<f32> {\n    let a = array<f32, 4>(1.0, 2.0, 3.0, 4.0);\n    \
                   return vec4<f32>(a[5]);\n}\n";
    let (kind, line, column, _) = located(invalid);
    assert_eq!(
        (kind, line, column),
        (ShaderErrorKind::Validate, Some(3), Some(22))
    );

    let denied = "fn material(i: LnMaterialIn) -> vec4<f32> {\n    let u = u32(i.uv.x * 9.0);\n    \
                  return vec4<f32>(f32(countOneBits(u)));\n}\n";
    let (kind, line, column, message) = located(denied);
    assert_eq!(
        (kind, line, column),
        (ShaderErrorKind::Portability, Some(3), Some(26))
    );
    assert!(message.contains("countOneBits"), "{message}");

    let half = "fn material(i: LnMaterialIn) -> vec4<f32> {\n    let h: f16 = f16(i.uv.x);\n    return vec4<f32>(f32(h));\n}\n";
    let (kind, line, column, _) = located(half);
    assert_eq!(
        (kind, line, column),
        (ShaderErrorKind::Portability, Some(2), Some(12))
    );
}

#[test]
fn columns_count_bytes_and_lines_count_newlines() {
    // Two two-byte characters before the error move the column by four, as naga counts it.
    let wide = "fn material(i: LnMaterialIn) -> vec4<f32> {\n    /* éé */ let a: f32 = 1u;\n    return ln_sprite(i) * a;\n}\n";
    let (kind, line, column, _) = located(wide);
    assert_eq!(
        (kind, line, column),
        (ShaderErrorKind::Parse, Some(2), Some(20))
    );
    // Windows line endings: the carriage return is the last byte of each line, so columns are unchanged.
    let crlf = "fn material(i: LnMaterialIn) -> vec4<f32> {\r\n    let a: f32 = 1u;\r\n    return ln_sprite(i) * a;\r\n}\r\n";
    let (_, line, column, _) = located(crlf);
    assert_eq!((line, column), (Some(2), Some(9)));
    // A file without a final newline keeps its own line numbers.
    let (_, line, column, _) = located(typed_without_newline());
    assert_eq!((line, column), (Some(2), Some(9)));
}

fn typed_without_newline() -> &'static str {
    "fn material(i: LnMaterialIn) -> vec4<f32> {\n    let a: f32 = 1u;\n    return ln_sprite(i) * a;\n}"
}
