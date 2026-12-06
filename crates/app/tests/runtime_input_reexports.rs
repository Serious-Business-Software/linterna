//! The app's action map, input state and graphics types are the runtime's own.

use std::any::TypeId;

#[test]
fn app_input_and_graphics_types_are_the_runtime_types() {
    assert_eq!(
        TypeId::of::<app::bindings::ActionMap>(),
        TypeId::of::<runtime::bindings::ActionMap>()
    );
    assert_eq!(
        TypeId::of::<app::input_state::InputState>(),
        TypeId::of::<runtime::input_state::InputState>()
    );
    assert_eq!(
        TypeId::of::<app::gfx::Gfx>(),
        TypeId::of::<runtime::gfx::Gfx>()
    );
}
