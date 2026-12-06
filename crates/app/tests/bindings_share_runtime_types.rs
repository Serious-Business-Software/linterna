//! The app's binding types are the runtime's own, not copies, so maps and sources pass freely between the two.

use std::any::TypeId;

#[test]
fn app_binding_types_are_the_runtime_types() {
    assert_eq!(
        TypeId::of::<app::bindings::Action>(),
        TypeId::of::<runtime::bindings::Action>()
    );
    assert_eq!(
        TypeId::of::<app::bindings::MouseButton>(),
        TypeId::of::<runtime::bindings::MouseButton>()
    );
    assert_eq!(
        TypeId::of::<app::bindings::PadButton>(),
        TypeId::of::<runtime::bindings::PadButton>()
    );
    assert_eq!(
        TypeId::of::<app::bindings::InputSource>(),
        TypeId::of::<runtime::bindings::InputSource>()
    );
    assert_eq!(
        TypeId::of::<app::bindings::BindingsError>(),
        TypeId::of::<runtime::bindings::BindingsError>()
    );
}
