//! A new test that does not compile on the parent is red whatever the error code (F-73).

use xtask::gate::checks::red_green::{RedResult, classify_parent_run};

#[test]
fn a_missing_operator_impl_is_red() {
    let out = "error[E0369]: cannot add `Fx` to `Fx`\nerror: could not compile `fixed`\n";
    assert_eq!(classify_parent_run(out, false), RedResult::MissingSymbols);
}

#[test]
fn a_missing_trait_impl_or_trait_method_is_red() {
    let out = "error[E0277]: the trait bound `Fx: Serialize` is not satisfied\nerror[E0407]: method `remap_node_ids` is not a member of trait `Component`\n";
    assert_eq!(classify_parent_run(out, false), RedResult::MissingSymbols);
}

#[test]
fn a_module_used_as_a_function_is_red() {
    let out = "error[E0423]: expected function, found module `triangulate`\n";
    assert_eq!(classify_parent_run(out, false), RedResult::MissingSymbols);
}

#[test]
fn a_failure_with_no_error_code_is_still_refused() {
    assert_eq!(
        classify_parent_run("error: linking with `cc` failed\n", false),
        RedResult::OtherCompileError(vec![])
    );
}
