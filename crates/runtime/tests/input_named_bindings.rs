//! Scripted registration for the resolver suite.

mod input_named_cases;
#[allow(dead_code)]
mod input_resolver;

use input_named_cases::assert_named_targets;
use input_resolver::TestResolver;

#[test]
fn named_bindings_resolve_to_declared_slots() {
    assert_named_targets(&TestResolver);
}
