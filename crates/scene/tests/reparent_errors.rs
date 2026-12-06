//! A failed reparent leaves the graph untouched.

use fixed::Vec2Fx;
use scene::{Node, Scene, SceneError, Transform};

fn v(x: i32, y: i32) -> Vec2Fx {
    Vec2Fx::new(fixed::Fx::from_int(x), fixed::Fx::from_int(y))
}

#[test]
fn an_out_of_range_child_index_changes_nothing() {
    let mut scene = Scene::<()>::new();
    let a = scene.add_root(Node::new("a"));
    let b = scene.add_root(Node::new("b"));
    let child = scene
        .add_child(
            a,
            Node::new("child").with_transform(Transform::offset(v(1, 2))),
        )
        .unwrap();
    let world = scene.world_transform(child).unwrap();
    let error = scene
        .reparent_at(child, Some(b), Some(99), true)
        .unwrap_err();
    assert!(matches!(error, SceneError::BadIndex { .. }));
    assert_eq!(scene.parent(child).unwrap(), Some(a));
    assert_eq!(scene.children(a).unwrap(), &[child]);
    assert_eq!(scene.children(b).unwrap(), &[]);
    assert_eq!(scene.world_transform(child).unwrap(), world);
}

#[test]
fn an_out_of_range_root_index_changes_nothing() {
    let mut scene = Scene::<()>::new();
    let a = scene.add_root(Node::new("a"));
    let b = scene.add_root(Node::new("b"));
    let error = scene.reparent_at(a, None, Some(99), false).unwrap_err();
    assert!(matches!(error, SceneError::BadRootIndex(99)));
    assert_eq!(scene.roots(), &[a, b]);
    assert_eq!(scene.parent(a).unwrap(), None);
}
