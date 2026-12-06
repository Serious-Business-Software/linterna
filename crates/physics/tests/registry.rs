use physics::{BackendId, DebugFlags, PhysicsError, Registry};

#[test]
fn registry_selects_an_exact_backend_identity() {
    let registry = Registry::default();
    let id = BackendId::new("example", 1, 2);
    assert_eq!(
        registry.find(&id).err(),
        Some(PhysicsError::UnsupportedBackend(id))
    );
    assert!(BackendId::new("", 1, 2).validate().is_err());
    assert!(BackendId::new("example", 1, 2).validate().is_ok());
    assert_eq!(registry.ids().count(), 0);
    assert!(DebugFlags::ALL.contains(DebugFlags::JOINTS));
    assert!(!DebugFlags::BOUNDS.contains(DebugFlags::JOINTS));
}
