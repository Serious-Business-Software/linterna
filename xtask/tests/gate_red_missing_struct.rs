use xtask::gate::checks::red_green::{RedResult, classify_parent_run};

/// E0422 ("cannot find struct, variant or union type") is what a test hits when it builds a
/// struct literal of a type the parent does not have yet, so it counts as missing symbols.
#[test]
fn a_missing_struct_literal_is_missing_symbols() {
    let out = "error[E0422]: cannot find struct, variant or union type `CastHit` in this scope\nerror: could not compile `physics`\n";
    assert_eq!(classify_parent_run(out, false), RedResult::MissingSymbols);
}

#[test]
fn a_missing_struct_alongside_other_missing_symbols_is_missing_symbols() {
    let out =
        "error[E0425]: cannot find function `cast`\nerror[E0422]: cannot find struct `CastHit`\n";
    assert_eq!(classify_parent_run(out, false), RedResult::MissingSymbols);
}

#[test]
fn a_real_type_error_next_to_a_missing_struct_is_still_reported() {
    let out = "error[E0422]: cannot find struct `CastHit`\nerror[E0308]: mismatched types\n";
    assert_eq!(
        classify_parent_run(out, false),
        RedResult::OtherCompileError(vec!["E0308".into()])
    );
}
