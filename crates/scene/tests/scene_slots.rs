use fixed::{Fx, WorldPos};
use scene::{Node, Scene, Transform};
#[test]
fn restored_holes_reuse_lowest_index_with_new_generation() {
    let mut s = Scene::<()>::new();
    let a = s.add_root(Node::new("a"));
    let b = s.add_child(a, Node::new("b")).unwrap();
    let c = s.add_root(Node::new("c"));
    s.remove(c).unwrap();
    let mut copy: Scene<()> = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
    copy.remove(a).unwrap();
    assert!(copy.is_empty());
    for old in [a, b, c] {
        let new = copy.add_root(Node::new("new"));
        assert_eq!(new.index(), old.index());
        assert!(copy.node(old).is_err());
    }
    assert_eq!(copy.len(), 3);
}
#[test]
fn parent_edit_after_one_child_read_refreshes_both_branches() {
    let mut s = Scene::<()>::new();
    let root = s.add_root(Node::new("root"));
    let a = s.add_child(root, Node::new("a")).unwrap();
    let b = s.add_child(root, Node::new("b")).unwrap();
    let c = s.add_child(a, Node::new("c")).unwrap();
    let d = s.add_child(b, Node::new("d")).unwrap();
    for id in [c, d] {
        s.world_transform(id).unwrap();
    }
    let pos = |x| WorldPos::from_units(Fx::from_int(x), Fx::ZERO);
    s.node_mut(root).unwrap().transform = Transform::at(pos(1));
    assert_eq!(s.world_transform(a).unwrap().position, pos(1));
    s.node_mut(root).unwrap().transform = Transform::at(pos(2));
    for id in [c, d, a, b] {
        assert_eq!(s.world_transform(id).unwrap().position, pos(2));
    }
}
