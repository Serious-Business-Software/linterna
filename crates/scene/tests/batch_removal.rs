use scene::{Node, Scene};
#[test]
fn batch_removal_preserves_interleaved_siblings_and_reused_slots() {
    let mut s = Scene::new();
    let root = s.add_root(Node::new("remove"));
    let keep = s.add_root(Node::new("keep"));
    for i in 0..18 {
        let id = s
            .add_child(if i % 3 == 0 { keep } else { root }, Node::new("child"))
            .unwrap();
        s.set_component(id, i).unwrap();
    }
    s.remove(root).unwrap();
    let reused = s.add_root(Node::new("reused"));
    assert_eq!(root.index(), reused.index());
    assert_ne!(root, reused);
    s.set_component(reused, 20).unwrap();
    assert_eq!(
        s.components().iter().map(|(_, v)| *v).collect::<Vec<_>>(),
        [20, 0, 3, 6, 9, 12, 15]
    );
}
