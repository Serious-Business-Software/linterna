use scene::{ComponentStore, NodeId};
#[test]
fn ordered_append_interleaves_with_reused_slots_and_replacements() {
    let mut store = ComponentStore::new();
    let a = NodeId::new(0, 1);
    let b = NodeId::new(1, 1);
    let c = NodeId::new(2, 1);
    let reused = NodeId::new(0, 2);
    assert_eq!(store.insert(a, 1), None);
    assert_eq!(store.insert(b, 2), None);
    assert_eq!(store.insert(b, 3), Some(2));
    assert_eq!(store.remove(a), Some(1));
    assert_eq!(store.insert(reused, 4), None);
    assert_eq!(store.insert(b, 3), Some(3));
    assert_eq!(store.insert(c, 5), None);
    assert_eq!(
        store.iter().map(|(id, v)| (id, *v)).collect::<Vec<_>>(),
        [(reused, 4), (b, 3), (c, 5)]
    );
}
