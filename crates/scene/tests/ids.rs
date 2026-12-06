//! Generational node identifiers name their slot and generation.

use scene::{NodeId, SceneError};

#[test]
fn a_node_id_carries_a_slot_and_generation() {
    let id = NodeId::new(7, 3);
    assert_eq!(id.index(), 7);
    assert_eq!(id.generation(), 3);
    assert_ne!(id, NodeId::new(7, 4));
    assert_ne!(id, NodeId::new(8, 3));
    assert_eq!(NodeId::from_index(7).index(), 7);
    assert_eq!(id.to_string(), "7:3");
}

#[test]
fn an_error_names_the_node_or_field() {
    let error = SceneError::UnknownNode(NodeId::new(2, 9));
    assert_eq!(error.to_string(), "unknown node 2:9");
    let error = SceneError::EmptyName;
    assert!(error.to_string().contains("empty"));
}
