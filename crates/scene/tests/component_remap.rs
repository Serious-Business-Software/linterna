//! A component without node references keeps its value when a prefab remaps ids.

use scene::{Component, NodeId, NodeMap};

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct Tag {
    name: String,
    weight: u32,
}

impl Component for Tag {}

#[test]
fn the_default_remap_leaves_a_component_unchanged() {
    let mut map = NodeMap::new();
    map.insert(NodeId::from_index(0), NodeId::from_index(7));
    map.insert(NodeId::from_index(1), NodeId::from_index(9));
    let mut tag = Tag {
        name: "crate".to_string(),
        weight: 3,
    };
    tag.remap_node_ids(&map);
    assert_eq!(
        tag,
        Tag {
            name: "crate".to_string(),
            weight: 3,
        }
    );
}
