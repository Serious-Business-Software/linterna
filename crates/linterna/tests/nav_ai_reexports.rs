//! Navigation meshes and AI are reachable through the facade, so a game needs only `linterna` (F-85).

#[test]
fn nav_and_ai_are_reexported() {
    let _ = std::any::type_name::<linterna::nav::NavMesh>();
    let _ = std::any::type_name::<linterna::nav::DynamicNavMesh>();
    let _ = std::any::type_name::<linterna::ai::Blackboard>();
    let _ = std::any::type_name::<linterna::ai::TransitionError<u8, u8>>();
}
